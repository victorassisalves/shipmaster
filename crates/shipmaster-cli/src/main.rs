//! `orq`: the command line entry point (ADR-004). `main` decodes argv and dispatches
//! `--version`, `run`, `report`, `status`, `queue`, `pending` (in `pending.rs`),
//! `answer` (in `answer.rs`), `watch` (in `watch.rs`), `close` (in `close.rs`), `item check`
//! (in `item.rs`) and `wait`; anything else prints the usage line and exits 2.
//!
//! It reads argv, calls `shipmaster-app`'s use cases, prints their results and picks the exit code
//! (ADR-012; items 080 and 093 to 097); of this workspace's crates it depends only on
//! `shipmaster-app` and `shipmaster-platform`, and watches SIGINT, SIGTERM and SIGHUP, gets the
//! interrupted run's refusal from `shipmaster-app` (items 095 and 081), stops the queue's notify
//! program through its handle and implements `SignalStop` (item 097).
#![forbid(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro,
    reason = "write through say or show, which ignore a failed write (item 063)"
)]
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]
#![cfg_attr(
    not(unix),
    allow(
        dead_code,
        unused_imports,
        reason = "the signal watch is Unix-only until ADR-011 stage 2 (item 091)"
    )
)]

use serde_json::Value;
use shipmaster_app::queue::QueueHandle;
use shipmaster_app::rules::{Environment, RunRequest};
use shipmaster_app::run::{RunEnd, RunOptions};
use shipmaster_app::{QueueStop, Refusal, RunEvent};
use shipmaster_platform::Cancel;
#[cfg(unix)]
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
#[cfg(unix)]
use signal_hook::iterator::Signals;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::time::Duration;

mod answer;
mod argv;
mod close;
mod item;
mod pending;
mod watch;

const USAGE: &str =
    "shipmaster: usage: shipmaster run <project> <item> [--dry-run] | shipmaster --version";
/// `orq report`'s own usage line (item 019); `USAGE` stays as it is.
const REPORT_USAGE: &str = "shipmaster: usage: shipmaster report <project> [<item>] [--json]";
/// `orq status`'s own usage line (item 028); `USAGE` stays as it is.
const STATUS_USAGE: &str = "shipmaster: usage: shipmaster status <file> [--json]";
/// `orq queue`'s own usage line (item 030); `USAGE` stays as it is.
const QUEUE_USAGE: &str = "shipmaster: usage: shipmaster queue <file> [--once]";
/// `shipmaster start`'s own usage line (item 143).
const START_USAGE: &str = "shipmaster: usage: shipmaster start <file>";
/// `shipmaster wait`'s own usage line (item 144).
const WAIT_USAGE: &str = "shipmaster: usage: shipmaster wait [<file>] <project> <id> [--after-merge] [--timeout=<minutes>]";

/// The signals that interrupt `orq run` (item 008 choice 1).
#[cfg(unix)]
const WATCHED: [i32; 3] = [SIGINT, SIGTERM, SIGHUP];
/// Set by the signal handler itself, at once: the run's cancel watches it (item 081), and the
/// main thread writes no result once it is set.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// How often `main` reads the first signal's record after an interrupted run (item 081).
const SIGNAL_POLL: Duration = Duration::from_millis(10);

/// How long the exit waits for its final stderr write (item 008 review round 1).
const WRITE_BOUND: Duration = Duration::from_secs(1);

/// Writes `text` and a newline to stderr from a thread of its own and waits at most
/// [`WRITE_BOUND`] for it: a stderr that never accepts the write cannot hold the exit.
fn write_stderr_bounded(text: String) {
    let (done, finished) = std::sync::mpsc::channel();
    let writer = std::thread::Builder::new()
        .name("orq-stderr".into())
        .spawn(move || {
            let _ = writeln!(std::io::stderr(), "{text}");
            let _ = done.send(());
        });
    if writer.is_ok() {
        let _ = finished.recv_timeout(WRITE_BOUND);
    }
}

/// Writes `text` and a newline to stdout from a thread of its own, under stdout's lock, and
/// waits at most [`WRITE_BOUND`] for it.
fn write_stdout_bounded(text: String) {
    let (done, finished) = std::sync::mpsc::channel();
    let writer = std::thread::Builder::new()
        .name("orq-stdout".into())
        .spawn(move || {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{text}");
            let _ = stdout.flush();
            let _ = done.send(());
        });
    if writer.is_ok() {
        let _ = finished.recv_timeout(WRITE_BOUND);
    }
}

#[cfg(unix)]
fn signal_name(signal: i32) -> &'static str {
    match signal {
        SIGINT => "SIGINT",
        SIGTERM => "SIGTERM",
        SIGHUP => "SIGHUP",
        _ => "a signal",
    }
}

/// Not Unix: `watch_signals` refuses, so no signal is ever recorded (item 081).
#[cfg(not(unix))]
fn signal_name(_signal: i32) -> &'static str {
    "a signal"
}

/// Registers the handlers and starts the watcher, which records the first signal's number
/// in the returned record (0 until then) and sets `INTERRUPTED`; the run use case stops the
/// sessions, and `main` writes and returns 128 + that number (item 081).
///
/// No handled signal is lost (item 008 review round 2): the iterator is registered before
/// the flag, so every signal that sets the flag also reaches the iterator. A signal that
/// reaches the iterator before the flag is registered is read here, on the main thread,
/// before this returns: the flag is set before the run starts, and `run` reads the record
/// only once the run's outcome says it was interrupted.
#[cfg(unix)]
fn watch_signals() -> std::io::Result<Arc<AtomicI32>> {
    let mut signals = Signals::new(WATCHED)?;
    for signal in WATCHED {
        signal_hook::flag::register(signal, &INTERRUPTED)?;
    }
    let first = Arc::new(AtomicI32::new(0));
    if let Some(early) = signals.pending().next() {
        first.store(early, Ordering::SeqCst);
        INTERRUPTED.store(true, Ordering::SeqCst);
        return Ok(first);
    }
    let record = Arc::clone(&first);
    std::thread::spawn(move || {
        // Later signals stay caught by the handlers and do nothing (choice 8).
        if let Some(signal) = signals.forever().next() {
            let _ = record.compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst);
            INTERRUPTED.store(true, Ordering::SeqCst);
        }
    });
    Ok(first)
}

/// Writes `orq run`'s end and returns its exit code (item 081): the result's refusal with 1,
/// or 0; after an interrupt, the worktree-kept line and the interrupted refusal for the first
/// signal, with 128 + its number.
fn run_end(end: RunEnd, first: &AtomicI32) -> ExitCode {
    match end {
        RunEnd::Finished(result) => {
            let _ = std::io::stdout().flush();
            match result {
                Ok(_) => ExitCode::SUCCESS,
                Err(refusal) => {
                    write_stderr_bounded(refusal.to_string());
                    ExitCode::from(1)
                }
            }
        }
        RunEnd::Interrupted(outcome) => {
            // Choice 8: every signal that set the flag is recorded within milliseconds.
            let signal = loop {
                let signal = first.load(Ordering::SeqCst);
                if signal != 0 {
                    break signal;
                }
                std::thread::sleep(SIGNAL_POLL);
            };
            // Item 160: the short git, gh and shipcraft calls given the run's cancel are
            // being stopped by the runner; the exit waits for that stop, bounded. A wait
            // that passes the bound is not reported.
            let _ = shipmaster_platform::runner::cancelled_calls_ended_within(
                shipmaster_platform::runner::STOP_BOUND,
            );
            let text = catch_unwind(AssertUnwindSafe(|| {
                outcome
                    .refusal(signal_name(signal))
                    .map(|refusal| refusal.to_string())
            }));
            if let Some(line) = outcome.worktree_kept() {
                write_stdout_bounded(line);
            }
            if let Ok(Some(text)) = text {
                write_stderr_bounded(text);
            }
            ExitCode::from(u8::try_from(128 + signal).unwrap_or(u8::MAX))
        }
    }
}

/// The slot decorators' notice sink: a line on stdout under its lock, unless a signal came.
fn slot_notice(line: &str) {
    let mut stdout = std::io::stdout().lock();
    if INTERRUPTED.load(Ordering::SeqCst) {
        return;
    }
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}

/// `orq run`'s progress event: its line written to stdout under its lock; `shipmaster-app` has
/// already folded the event into the run state (item 095).
/// Item 055: once the signal came, the line is not written, so `main`'s lines are the last
/// ones; item 096: it returns instead of parking.
fn progress_line(event: &RunEvent) {
    let mut stdout = std::io::stdout().lock();
    if INTERRUPTED.load(Ordering::SeqCst) {
        return;
    }
    let _ = writeln!(stdout, "{event}");
    let _ = stdout.flush();
}

fn usage() -> ExitCode {
    say(USAGE);
    ExitCode::from(2)
}

/// `--ci-cap` and `--review-cap`: exactly one ASCII digit from 1 to 5 (item 020).
fn cap_value(text: &str) -> Option<u8> {
    match text.as_bytes() {
        [digit @ b'1'..=b'5'] => Some(digit - b'0'),
        _ => None,
    }
}

/// Stores a flag's value once; a second one, or a bad one, is a usage error.
fn once<T>(slot: &mut Option<T>, value: Option<T>) -> Result<(), ()> {
    match (slot.is_some(), value) {
        (false, Some(value)) => {
            *slot = Some(value);
            Ok(())
        }
        _ => Err(()),
    }
}

/// An item id as item 024 reads it: 1 to 40 bytes of `a` to `z`, `0` to `9` and `_`, the
/// first a letter or a digit.
pub(crate) fn is_item_id(item: &str) -> bool {
    let bytes = item.as_bytes();
    (1..=40).contains(&bytes.len())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
        && bytes[0] != b'_'
}

fn run(args: &[String]) -> ExitCode {
    let mut dry_run = false;
    let mut worktree = false;
    let mut pack = false;
    let mut draft = false;
    let (mut ci_cap, mut review_cap) = (None, None);
    let (mut merge_wait, mut notify, mut queue) = (None, None, None);
    // Item 161: a bare `--queue`, the installation queue's file.
    let mut bare_queue = None;
    let mut positional = Vec::new();
    for arg in args {
        let flag = if arg == "--dry-run" {
            dry_run = true;
            Ok(())
        } else if arg == "--worktree" {
            worktree = true;
            Ok(())
        } else if arg == "--pack" {
            pack = true;
            Ok(())
        } else if arg == "--draft" {
            draft = true;
            Ok(())
        } else if let Some(value) = arg.strip_prefix("--ci-cap=") {
            once(&mut ci_cap, cap_value(value))
        } else if let Some(value) = arg.strip_prefix("--review-cap=") {
            once(&mut review_cap, cap_value(value))
        } else if let Some(value) = arg.strip_prefix("--merge-wait=") {
            once(&mut merge_wait, shipmaster_app::merge_wait_minutes(value))
        } else if let Some(value) = arg.strip_prefix("--notify=") {
            let path = Some(value).filter(|path| path.starts_with('/'));
            once(&mut notify, path)
        } else if let Some(value) = arg.strip_prefix("--queue=") {
            once(&mut queue, Some(value).filter(|file| !file.is_empty()))
        } else if arg == "--queue" {
            once(&mut bare_queue, Some(()))
        } else if arg.starts_with('-') {
            Err(())
        } else {
            positional.push(arg.as_str());
            Ok(())
        };
        if flag.is_err() {
            return usage();
        }
    }
    let [project, item] = positional[..] else {
        return usage();
    };
    if (queue.is_some() && bare_queue.is_some())
        || ((queue.is_some() || bare_queue.is_some()) && !is_item_id(item))
    {
        return usage();
    }
    let installed;
    if !dry_run {
        let env = Environment::read();
        // Item 161 (choice 5): outside an agent session, a bare `--queue` is the installation
        // queue's file; inside one, the run's own session refusal comes first.
        if bare_queue.is_some() && !env.agent_session {
            let rule = shipmaster_platform::data_rule();
            match shipmaster_app::find::run_queue(rule, &home_vars()) {
                Ok(file) => {
                    installed = file.to_string_lossy().into_owned();
                    queue = Some(installed.as_str());
                }
                Err(refusal) => {
                    say(refusal);
                    return ExitCode::from(1);
                }
            }
        }
        // Items 073, 049, 050, 026, 020, 052 and 027: the safety checks of a write run, in
        // their order, before anything else of the run; the run use case applies them and
        // keeps the item lock (items 093 and 100).
        let request = RunRequest {
            project,
            item,
            worktree,
            draft,
            queue,
            notify,
        };
        let options = RunOptions {
            pack,
            ci_cap,
            review_cap,
            merge_wait,
            // Item 096: `orq run`'s item lock holds until its process exits (item 027).
            lock_ends_with_run: false,
        };
        let prepared = match shipmaster_app::run::check_and_prepare(&request, options, &env) {
            Ok(prepared) => prepared,
            Err(refusal) => {
                say(refusal);
                return ExitCode::from(1);
            }
        };
        let first = match watch_signals() {
            Ok(first) => first,
            Err(error) => {
                say(Refusal::new(
                    "shipmaster",
                    "signal handlers cannot be installed",
                    &error.to_string(),
                    "run shipmaster run again; if it fails again, report the detail",
                ));
                return ExitCode::from(1);
            }
        };
        let cancel = Cancel::watching(&INTERRUPTED);
        let end =
            prepared.run_until_cancelled(&cancel, Arc::new(slot_notice), Box::new(progress_line));
        return run_end(end, &first);
    }
    match shipmaster_app::run::dry_run(project, item) {
        Ok(plan) => {
            show(plan);
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            say(refusal);
            ExitCode::from(1)
        }
    }
}

/// `orq report <project> [<item>] [--json]` (item 019): reads the journal, then
/// `shipcraft report --json` once (item 041); starts no session and installs no signal
/// handler.
fn report(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--json" {
            continue;
        } else if arg.starts_with('-') {
            return report_usage(json);
        } else {
            positional.push(arg.as_str());
        }
    }
    let (project, item) = match positional[..] {
        [project] => (project, None),
        [project, item] => (project, Some(item)),
        _ => return report_usage(json),
    };
    let numbers = match shipmaster_app::read::report(project, item) {
        Ok(numbers) => numbers,
        Err(refusal) => return refuse("report", json, &refusal),
    };
    {
        let mut stderr = std::io::stderr().lock();
        for notice in numbers.notices() {
            let _ = writeln!(stderr, "{notice}");
        }
    }
    let text = if json {
        serde_json::to_string_pretty(&shipmaster_app::json::report_document(&numbers))
            .unwrap_or_default()
    } else {
        numbers.to_string()
    };
    let mut stdout = std::io::stdout().lock();
    // A closed pipe (`orq report | head`) is not an error of the report.
    let _ = writeln!(stdout, "{text}");
    let _ = stdout.flush();
    ExitCode::SUCCESS
}

fn report_usage(json: bool) -> ExitCode {
    usage_error("report", json, REPORT_USAGE)
}

fn main() -> ExitCode {
    let args = match argv::decode(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(code) => return code,
    };
    match args.first().map(String::as_str) {
        Some("--version") if args.len() == 1 => {
            show(format_args!("shipmaster {}", env!("SHIPMASTER_VERSION")));
            ExitCode::SUCCESS
        }
        Some("run") => run(&args[1..]),
        Some("report") => report(&args[1..]),
        Some("status") => status(&args[1..]),
        Some("queue") => queue(&args[1..]),
        Some("start") => start(&args[1..]),
        Some("pending") => pending::pending(&args[1..]),
        Some("answer") => answer::answer(&args[1..]),
        Some("watch") => watch::watch(&args[1..]),
        Some("close") => close::close(&args[1..]),
        Some("wait") => wait(&args[1..]),
        Some("item") => item::item(&args[1..]),
        _ => usage(),
    }
}

/// `orq status <file> [--json]` (item 028): reads the queue file and each project's facts
/// without writing, takes no lock a run waits for, never fetches and installs no signal handler.
fn status(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--json" {
            continue;
        } else if arg.starts_with('-') {
            return status_usage(json);
        } else {
            positional.push(arg.as_str());
        }
    }
    let (file, installation) = match positional[..] {
        [file] => (PathBuf::from(file), false),
        [] => match found_file("status", json, true) {
            Ok(Some(found)) => (found.file, found.installation),
            Ok(None) => return status_usage(json),
            Err(code) => return code,
        },
        _ => return status_usage(json),
    };
    let read = shipmaster_app::read::status_at(&file, installation);
    let shipmaster_app::read::QueueRead { spec, view } = match read {
        Ok(read) => read,
        Err(refusal) => return refuse("status", json, &refusal),
    };
    let text = if json {
        serde_json::to_string_pretty(&shipmaster_app::json::status_document(&spec, &view))
            .unwrap_or_default()
    } else {
        view.to_string()
    };
    let mut stdout = std::io::stdout().lock();
    // A closed pipe (`orq status | head`) is not an error of the view.
    let _ = writeln!(stdout, "{text}");
    let _ = stdout.flush();
    ExitCode::SUCCESS
}

/// Items 142 and 153: the queue file of `command` with no file given: the installation
/// queue, else, when `list` is true, the listed queue file of the working directory's
/// project; `None` for the usage line, `Err` once a refusal is written. Only here does
/// shipmaster read `SHIPMASTER_HOME`, `HOME` and `XDG_DATA_HOME` for it (ADR-018 decision 2).
pub(crate) fn found_file(
    command: &str,
    json: bool,
    list: bool,
) -> Result<Option<shipmaster_app::find::FoundQueue>, ExitCode> {
    let vars = home_vars();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let rule = shipmaster_platform::data_rule();
    shipmaster_app::find::queue_for(command, rule, &vars, &cwd, &Environment::read(), list)
        .map_err(|refusal| refuse(command, json, &refusal))
}

/// Item 161: the installation queue's file of `command` given no file, never the list:
/// `None` inside an agent session or with no installation queue, for the usage line; `Err`
/// once a refusal is written.
pub(crate) fn installed(command: &str, json: bool) -> Result<Option<PathBuf>, ExitCode> {
    Ok(found_file(command, json, false)?.map(|found| found.file))
}

/// The three variables of the data folder (item 153), read here only.
pub(crate) fn home_vars() -> shipmaster_app::find::HomeVars {
    shipmaster_app::find::HomeVars {
        shipmaster_home: std::env::var_os("SHIPMASTER_HOME"),
        home: std::env::var_os("HOME"),
        xdg_data_home: std::env::var_os("XDG_DATA_HOME"),
    }
}

fn status_usage(json: bool) -> ExitCode {
    usage_error("status", json, STATUS_USAGE)
}

/// `orq queue`'s first stop signal (item 032): set by the handler, 0 before one.
static QUEUE_FIRST: AtomicUsize = AtomicUsize::new(0);
/// Armed by the first stop signal: a second one exits at once with 128 + its number.
static QUEUE_ARMED: AtomicBool = AtomicBool::new(false);

/// The `QueueStop` port over [`QUEUE_FIRST`] (item 032).
struct SignalStop;
impl QueueStop for SignalStop {
    fn stopped(&self) -> Option<i32> {
        match QUEUE_FIRST.load(Ordering::SeqCst) {
            0 => None,
            n => i32::try_from(n).ok(),
        }
    }
}

/// True when SIGHUP was inherited as ignored, as under `nohup` (item 032 choice 8): a shell
/// that sends itself SIGHUP then lives and exits 0 (through the support layer, item 091).
#[cfg(unix)]
fn hangup_ignored() -> bool {
    shipmaster_platform::hangup_ignored()
}

/// Item 032: the flags over `WATCHED` (SIGHUP left out when it was ignored). The first
/// signal stores its number and arms; a second exits at once with 128 + its number.
/// Item 070: with a notify handle, a watcher thread, set up before the flags, stops the
/// notify program at the first signal, so a running one's group is killed and no later one
/// starts.
#[cfg(unix)]
fn watch_queue_signals(notify: Option<QueueHandle>) -> std::io::Result<()> {
    let ignored = hangup_ignored();
    let watched: Vec<i32> = WATCHED
        .into_iter()
        .filter(|signal| !(*signal == SIGHUP && ignored))
        .collect();
    if let Some(notify) = notify {
        let mut signals = Signals::new(&watched)?;
        std::thread::spawn(move || {
            if signals.forever().next().is_some() {
                notify.stop();
            }
        });
    }
    for signal in WATCHED {
        if signal == SIGHUP && ignored {
            continue;
        }
        let number = usize::try_from(signal).map_err(std::io::Error::other)?;
        signal_hook::flag::register_conditional_shutdown(signal, 128 + signal, &QUEUE_ARMED)?;
        signal_hook::flag::register_usize(signal, &QUEUE_FIRST, number)?;
        signal_hook::flag::register(signal, &QUEUE_ARMED)?;
    }
    Ok(())
}

/// `orq queue <file> [--once]` (item 030): holds the queue lock, plans from the facts
/// `orq status` gathers and starts each item it can as an `orq run --worktree --queue`
/// child. On SIGINT, SIGTERM or SIGHUP (item 032) it starts nothing more, prints a line per
/// child that keeps running and exits 128 + n; its children, in their own process groups,
/// get no signal.
fn queue(args: &[String]) -> ExitCode {
    let mut once = false;
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--once" {
            once = true;
        } else if arg.starts_with('-') {
            return queue_usage();
        } else {
            positional.push(arg.as_str());
        }
    }
    // Item 161: with no file, the installation queue; never the list.
    let (file, installation) = match positional[..] {
        [file] => (PathBuf::from(file), false),
        [] => match installed("queue", false) {
            Ok(Some(file)) => (file, true),
            Ok(None) => return queue_usage(),
            Err(code) => return code,
        },
        _ => return queue_usage(),
    };
    let env = Environment::read();
    let prepared = match shipmaster_app::queue::prepare_at(&file, installation, &env) {
        Ok(prepared) => prepared,
        Err(refusal) => {
            say(refusal);
            return ExitCode::from(1);
        }
    };
    // Item 142: the file goes in the home list before the signal handlers and the lock; a
    // list that cannot be written prints one line and never stops the queue.
    let home = shipmaster_app::find::home_folder(std::env::var_os("HOME"));
    if let Some(line) = prepared.record(home.as_deref()) {
        say(line);
    }
    let program = match own_program("queue") {
        Ok(program) => program,
        Err(code) => return code,
    };
    if let Err(e) = watch_queue_signals(prepared.handle()) {
        say(Refusal::new(
            "shipmaster",
            "shipmaster queue cannot install its signal handlers",
            &e.to_string(),
            "report the detail; shipmaster queue does not start without them",
        ));
        return ExitCode::from(1);
    }
    let mut out = |line: &str| {
        let mut stdout = std::io::stdout().lock();
        // A closed stdout is not an error of the queue.
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    };
    match prepared.run(&program, once, &SignalStop, &mut out) {
        Ok(end) => ExitCode::from(end.exit_code()),
        Err(refusal) => {
            say(refusal);
            ExitCode::from(1)
        }
    }
}

/// The program's own canonical path; else `command`'s refusal, printed, and exit 1.
fn own_program(command: &str) -> Result<std::path::PathBuf, ExitCode> {
    std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|e| {
            say(Refusal::new(
                "shipmaster",
                &format!("shipmaster {command} cannot find its own program"),
                &e.to_string(),
                &format!("run shipmaster {command} through the full path of the shipmaster program, then report the detail if it fails again"),
            ));
            ExitCode::from(1)
        })
}

/// `shipmaster start <file>` (item 143): `shipmaster queue <file>` in the background; it
/// returns once that queue holds its lock, or says which queue already holds it.
fn start(args: &[String]) -> ExitCode {
    let (file, installation) = match args {
        [file] if !file.starts_with('-') => (PathBuf::from(file), false),
        // Item 161: with no file, the installation queue; never the list.
        [] => match installed("start", false) {
            Ok(Some(file)) => (file, true),
            Ok(None) => return start_usage(),
            Err(code) => return code,
        },
        _ => return start_usage(),
    };
    let program = match own_program("start") {
        Ok(program) => program,
        Err(code) => return code,
    };
    let env = Environment::read();
    match shipmaster_app::queue::start_at(&file, installation, &program, &env) {
        Ok(started) => {
            show(shipmaster_app::queue::started_text_at(
                &started,
                installation,
            ));
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            say(refusal);
            ExitCode::from(1)
        }
    }
}

/// `shipmaster wait [<file>] <project> <id> [--after-merge] [--timeout=<minutes>]` (item
/// 144): reads what `status` reads every 5 s until the item needs someone; prints two lines
/// and exits 0, 10, 11, 12 or 20. Installs no signal handler.
fn wait(args: &[String]) -> ExitCode {
    let (mut after_merge, mut timeout) = (None, None);
    let mut positional = Vec::new();
    for arg in args {
        let flag = if arg == "--after-merge" {
            once(&mut after_merge, Some(true))
        } else if let Some(value) = arg.strip_prefix("--timeout=") {
            let minutes = Some(value)
                .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|n| (1..=1440).contains(n));
            once(&mut timeout, minutes)
        } else if arg.starts_with('-') {
            Err(())
        } else {
            positional.push(arg.as_str());
            Ok(())
        };
        if flag.is_err() {
            return wait_usage();
        }
    }
    let (typed, project, item) = match positional[..] {
        [file, project, item] => (Some(file), project, item),
        [project, item] => (None, project, item),
        _ => return wait_usage(),
    };
    // Before the list is read: a bad id is a usage error whatever the list holds.
    if !is_item_id(item) {
        return wait_usage();
    }
    let (file, installation) = match typed {
        Some(file) => (PathBuf::from(file), false),
        None => match found_file("wait", false, true) {
            Ok(Some(found)) => (found.file, found.installation),
            Ok(None) => return wait_usage(),
            Err(code) => return code,
        },
    };
    let minutes = timeout.unwrap_or(60);
    match shipmaster_app::wait::wait(
        &file,
        typed.is_some(),
        installation,
        project,
        item,
        after_merge.is_some(),
        minutes,
    ) {
        Ok(waited) => {
            show(&waited.text);
            ExitCode::from(waited.end.exit_code())
        }
        Err(refusal) => refuse("wait", false, &refusal),
    }
}

pub(crate) fn wait_usage() -> ExitCode {
    say(WAIT_USAGE);
    ExitCode::from(2)
}

pub(crate) fn start_usage() -> ExitCode {
    say(START_USAGE);
    ExitCode::from(2)
}

fn queue_usage() -> ExitCode {
    say(QUEUE_USAGE);
    ExitCode::from(2)
}

/// Writes `text` and a newline to stderr. A failed write, such as a closed pipe, is ignored:
/// the command keeps its own exit code (item 063; spec-06 point 1).
fn say(text: impl std::fmt::Display) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Item 082: `refusal` of `command`, exit 1. Under `--json`, its `shipmaster-error` document on
/// stdout; else its lines on stderr, as before.
pub(crate) fn refuse(command: &str, json: bool, refusal: &Refusal) -> ExitCode {
    if json {
        show_json(&shipmaster_app::json::refusal_document(command, refusal));
    } else {
        say(refusal);
    }
    ExitCode::from(1)
}

/// Item 082: the usage `line` of `command`, exit 2. Under `--json`, the `shipmaster-error`
/// document with code `usage` on stdout; else the line on stderr, as before.
pub(crate) fn usage_error(command: &str, json: bool, line: &str) -> ExitCode {
    if json {
        show_json(&shipmaster_app::json::usage_document(command, line));
    } else {
        say(line);
    }
    ExitCode::from(2)
}

/// Item 082: `value` as pretty JSON on stdout, as `show` writes.
pub(crate) fn show_json(value: &Value) {
    show(serde_json::to_string_pretty(value).unwrap_or_default());
}

/// Writes `text` and a newline to stdout under its lock and flushes it. A failed write is
/// ignored, as item 019 does for `orq report` (item 063).
pub(crate) fn show(text: impl std::fmt::Display) {
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

/// Not Unix: the signal watch of `orq run` refuses until ADR-011 stage 2 (item 091), so
/// `orq run` refuses before it starts anything.
#[cfg(not(unix))]
fn watch_signals() -> std::io::Result<Arc<AtomicI32>> {
    Err(shipmaster_platform::unsupported())
}

/// Not Unix: the signal watch of `orq queue` refuses until ADR-011 stage 2 (item 091), so
/// `orq queue` refuses before it starts anything.
#[cfg(not(unix))]
fn watch_queue_signals(_notify: Option<QueueHandle>) -> std::io::Result<()> {
    Err(shipmaster_platform::unsupported())
}
