//! Item 078: the one command runner for git, gh and shipcraft. Portable code with no `cfg`:
//! each call gets a deadline and an optional cancel. The child stays in the caller's process
//! group; on a deadline or a cancel the runner stops the child itself (SIGTERM through
//! [`crate::signal_process`], then `Child::kill` after a grace), never a group, and never a
//! child it has already reaped (ADR-011's command runner amendment).
//! Item 101: the stop reaches the child's descendants too, found in [`crate::process_table`]
//! while the child still holds them, whatever their group. Each output keeps its first and
//! last [`OUTPUT_KEEP`] bytes, with [`cut_marker`] in place of the bytes read and dropped.

use crate::{GroupSignal, ProcessRow, process_table, signal_process};
use std::{
    collections::{HashSet, VecDeque},
    io::{self, Read, Write},
    process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Output, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Item 101: each output keeps at most its first and its last 8 MiB; the bytes between are
/// read and dropped, and [`cut_marker`] stands in their place.
pub const OUTPUT_KEEP: usize = 8 * 1024 * 1024;

/// Item 101: what stands between the kept head and tail of an output that lost `cut` bytes:
/// `"\n[orq: <cut> bytes cut]\n"`.
pub fn cut_marker(cut: u64) -> String {
    format!("\n[shipmaster: {cut} bytes cut]\n")
}

/// 5 minutes.
pub const SHORT_DEADLINE: Duration = Duration::from_secs(5 * 60);
/// 60 minutes.
pub const LONG_DEADLINE: Duration = Duration::from_secs(60 * 60);

/// How often the runner looks at the child, the pipes and the cancel.
const POLL: Duration = Duration::from_millis(10);
/// How long a child has to exit after SIGTERM before it is killed.
const TERM_GRACE: Duration = Duration::from_secs(3);
/// How long the pipes' threads have to finish once the child is stopped.
const PIPE_GRACE: Duration = Duration::from_secs(2);
/// How often the stop reads the process table while a descendant is left.
const TABLE_POLL: Duration = Duration::from_millis(100);

/// Item 160: how long the exit waits for the calls given a cancel to be stopped: the
/// SIGTERM grace (3 s), the pipe grace (2 s), and 1 s for the process table and the signals.
pub const STOP_BOUND: Duration = Duration::from_secs(6);

/// Item 160: the calls of this process given a cancel that have not returned yet, counted
/// from before their first cancel check to their return.
static CANCELLABLE_CALLS: AtomicUsize = AtomicUsize::new(0);

/// Counts one call given a cancel while it lives.
struct Counted;

impl Counted {
    fn start(cancel: Option<&AtomicBool>) -> Option<Counted> {
        cancel.map(|_| {
            CANCELLABLE_CALLS.fetch_add(1, Ordering::SeqCst);
            Counted
        })
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        CANCELLABLE_CALLS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Item 160: true once no call given a cancel is running in this process, read every
/// 10 ms, at most `bound`. Once the cancel is set, a call that starts later reads it after
/// it is counted and starts nothing, so a 0 read then stays 0 for that cancel's calls.
pub fn cancelled_calls_ended_within(bound: Duration) -> bool {
    let until = Instant::now() + bound;
    loop {
        if CANCELLABLE_CALLS.load(Ordering::SeqCst) == 0 {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(POLL);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits<'a> {
    /// From the spawn to the end of both pipes.
    pub deadline: Duration,
    /// Once set, the call starts nothing or stops what it started.
    pub cancel: Option<&'a AtomicBool>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Exited(Output),
    DeadlinePassed { stdout: Vec<u8>, stderr: Vec<u8> },
    Cancelled,
}

/// Item 101: an output's first [`OUTPUT_KEEP`] bytes, its last ones, and how many between
/// were dropped. Once taken, it keeps nothing more.
#[derive(Default)]
struct Kept {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    cut: u64,
    taken: bool,
}

impl Kept {
    fn push(&mut self, mut chunk: &[u8]) {
        if self.taken {
            return;
        }
        let room = OUTPUT_KEEP.saturating_sub(self.head.len()).min(chunk.len());
        self.head.extend_from_slice(&chunk[..room]);
        chunk = &chunk[room..];
        self.tail.extend(chunk);
        let over = self.tail.len().saturating_sub(OUTPUT_KEEP);
        if over > 0 {
            self.tail.drain(..over);
            self.cut += over as u64;
        }
    }

    fn take(&mut self) -> Vec<u8> {
        self.taken = true;
        let mut bytes = std::mem::take(&mut self.head);
        if self.cut > 0 {
            bytes.extend_from_slice(cut_marker(self.cut).as_bytes());
        }
        bytes.extend(std::mem::take(&mut self.tail));
        bytes
    }
}

/// One pipe read to its end on its own thread; the bytes so far stay readable.
struct Pipe {
    bytes: Arc<Mutex<Kept>>,
    done: Arc<AtomicBool>,
}

impl Pipe {
    fn read<R: Read + Send + 'static>(source: Option<R>) -> Pipe {
        let bytes = Arc::new(Mutex::new(Kept::default()));
        let done = Arc::new(AtomicBool::new(false));
        match source {
            None => done.store(true, Ordering::SeqCst),
            Some(mut source) => {
                let (into, finished) = (Arc::clone(&bytes), Arc::clone(&done));
                thread::spawn(move || {
                    let mut chunk = [0u8; 64 * 1024];
                    loop {
                        match source.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => into
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(&chunk[..n]),
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                            Err(_) => break,
                        }
                    }
                    finished.store(true, Ordering::SeqCst);
                });
            }
        }
        Pipe { bytes, done }
    }

    fn done(&self) -> bool {
        self.done.load(Ordering::SeqCst)
    }

    fn take(&self) -> Vec<u8> {
        self.bytes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

fn cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

/// Runs `command` with `input` (or `/dev/null`) on its standard input and both outputs
/// piped, until it ends, its deadline passes or its cancel is set. A spawn error is `Err`
/// with its kind kept.
pub fn run(command: &mut Command, input: Option<&[u8]>, limits: Limits<'_>) -> io::Result<Ended> {
    let _counted = Counted::start(limits.cancel);
    if cancelled(limits.cancel) {
        return Ok(Ended::Cancelled);
    }
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let start = Instant::now();
    // The writer counts as a third pipe: the call is over only once it has finished. A child
    // that exits before reading all of it closes the pipe and the write fails at once (its
    // exit tells what happened); a descendant that keeps stdin open and never reads holds
    // the writer until the deadline or the cancel, like a grandchild holding stdout. The
    // runner never joins it, so a blocked writer is left behind, never waited for.
    let written = Arc::new(AtomicBool::new(true));
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        let input = input.to_vec();
        written.store(false, Ordering::SeqCst);
        let finished = Arc::clone(&written);
        thread::spawn(move || {
            let _ = stdin.write_all(&input);
            drop(stdin);
            finished.store(true, Ordering::SeqCst);
        });
    }
    let stdout = Pipe::read::<ChildStdout>(child.stdout.take());
    let stderr = Pipe::read::<ChildStderr>(child.stderr.take());
    let mut status: Option<ExitStatus> = None;
    loop {
        if status.is_none() {
            match child.try_wait() {
                Ok(found) => status = found,
                Err(e) => {
                    stop(&mut child, false, &stdout, &stderr);
                    drop((stdout.take(), stderr.take()));
                    return Err(e);
                }
            }
        }
        // Read before the completion check, so a child that exits by itself in the same
        // poll in which the deadline passes is `DeadlinePassed` (item 078, L4).
        let passed = start.elapsed() >= limits.deadline;
        if !passed
            && let Some(status) = status
            && stdout.done()
            && stderr.done()
            && written.load(Ordering::SeqCst)
        {
            return Ok(Ended::Exited(Output {
                status,
                stdout: stdout.take(),
                stderr: stderr.take(),
            }));
        }
        if cancelled(limits.cancel) {
            stop(&mut child, status.is_some(), &stdout, &stderr);
            // A reader left behind on a pipe a process out of reach holds keeps nothing
            // more, and what it kept so far is freed now (item 101, choice 10).
            drop((stdout.take(), stderr.take()));
            return Ok(Ended::Cancelled);
        }
        if passed {
            stop(&mut child, status.is_some(), &stdout, &stderr);
            return Ok(Ended::DeadlinePassed {
                stdout: stdout.take(),
                stderr: stderr.take(),
            });
        }
        thread::sleep(POLL);
    }
}

/// Stops the child and its descendants (item 101): the process table is read once, then
/// SIGTERM to the child and to each descendant, up to [`TERM_GRACE`] for the child to exit
/// and every descendant to be gone, then `Child::kill` and SIGKILL to what still runs and
/// to the descendants it has by then. A child already reaped gets nothing, nor do the
/// processes it left, since its pid may name another process by now. Then up to
/// [`PIPE_GRACE`] for the pipes' threads; one still blocked on a pipe a process out of
/// reach holds is left behind.
fn stop(child: &mut Child, reaped: bool, stdout: &Pipe, stderr: &Pipe) {
    if !reaped {
        let pid = child.id();
        let mut left = process_table()
            .map(|table| descendants(&table, &[pid]))
            .unwrap_or_default();
        let _ = signal_process(GroupSignal::Term, pid);
        for found in &left {
            let _ = signal_process(GroupSignal::Term, found.pid);
        }
        let until = Instant::now() + TERM_GRACE;
        let mut exited = false;
        let mut read_at = Instant::now();
        while Instant::now() < until {
            if !exited {
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => exited = true,
                    Ok(None) => {}
                }
            }
            if !left.is_empty() && read_at.elapsed() >= TABLE_POLL {
                read_at = Instant::now();
                if let Ok(table) = process_table() {
                    left.retain(|found| running(&table, found));
                }
            }
            if exited && left.is_empty() {
                break;
            }
            thread::sleep(POLL);
        }
        if !exited || !left.is_empty() {
            let table = process_table().unwrap_or_default();
            left.retain(|found| running(&table, found));
            let mut roots: Vec<u32> = left.iter().map(|found| found.pid).collect();
            if !exited {
                roots.push(pid);
                let _ = child.kill();
            }
            let mut killed = HashSet::new();
            for found in left.iter().chain(&descendants(&table, &roots)) {
                if killed.insert(found.pid) {
                    let _ = signal_process(GroupSignal::Kill, found.pid);
                }
            }
        }
        let _ = child.wait();
    }
    let until = Instant::now() + PIPE_GRACE;
    while !(stdout.done() && stderr.done()) && Instant::now() < until {
        thread::sleep(POLL);
    }
}

/// Every process of `table` whose parent chain reaches one of `roots`, the roots left out;
/// zombies are left out and not walked through.
fn descendants(table: &[ProcessRow], roots: &[u32]) -> Vec<ProcessRow> {
    let mut seen: HashSet<u32> = roots.iter().copied().collect();
    let mut queue: VecDeque<u32> = roots.iter().copied().collect();
    let mut found = Vec::new();
    while let Some(parent) = queue.pop_front() {
        for row in table {
            if row.parent == parent && !row.zombie && seen.insert(row.pid) {
                queue.push_back(row.pid);
                found.push(row.clone());
            }
        }
    }
    found
}

/// Whether `found` still runs in `table`: its pid, not a zombie, started within 1 s of it.
fn running(table: &[ProcessRow], found: &ProcessRow) -> bool {
    table
        .iter()
        .any(|row| row.pid == found.pid && !row.zombie && row.started.abs_diff(found.started) <= 1)
}

/// `timed out after <seconds> s`, then `: ` and the last line of stderr that is not blank
/// (stdout's when stderr has none), trimmed, every control character but tab dropped.
pub fn deadline_detail(deadline: Duration, stdout: &[u8], stderr: &[u8]) -> String {
    let how = format!("timed out after {} s", deadline.as_secs());
    let last = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .lines()
            .rev()
            .map(|line| {
                line.chars()
                    .filter(|c| *c == '\t' || !c.is_control())
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .find(|line| !line.is_empty())
    };
    match last(stderr).or_else(|| last(stdout)) {
        Some(line) => format!("{how}: {line}"),
        None => how,
    }
}
