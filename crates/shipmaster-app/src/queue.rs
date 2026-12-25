//! `orq queue`'s use case (ADR-012, item 097), in two steps so an entry point can install
//! its signal handlers in between: [`prepare`] makes the checks before the lock, and
//! [`PreparedQueue::run`] builds the ports and runs the queue loop (item 030). It never
//! reads argv, prints or exits.
use crate::read::{GitBaseFetch, gather_projects};
use crate::rules::{Environment, SessionCommand, notify_program, session_refusal};
use shipmaster_adapter_agent::ChildProcesses;
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::QueueFile;
use shipmaster_adapter_journal::{ItemLockFiles, ProjectQueueLockFile, QueueLockFile, SystemClock};
use shipmaster_adapter_notify::CommandNotifier;
use shipmaster_core::{
    ChildExit, Children, ProjectLockTake, ProjectQueueLock, QueueEnd, QueueFacts, QueueFactsRead,
    QueuePorts, QueueProject, QueueSource, QueueSpec, QueueStop, Refusal, Timestamp, ToolError,
    VcsDirs, pending_waits, queue_facts_of, queue_loop, status_view,
};
use std::path::Path;
use std::time::SystemTime;

/// What `orq queue` read and checked before its lock: the queue file's source, its spec
/// and its notifier.
pub struct PreparedQueue {
    source: QueueFile,
    spec: QueueSpec,
    notifier: Option<CommandNotifier>,
}

/// Stops the queue's notify program (item 070); only a queue file with `--notify` gives one.
#[derive(Clone)]
pub struct QueueHandle {
    notifier: CommandNotifier,
}

impl QueueHandle {
    /// Stops the notify program: a running one's group is killed and no later one starts.
    pub fn stop(&self) {
        self.notifier.stop();
    }
}

/// `orq queue <file>`'s checks before its lock, in today's order: the `ORQ_SESSION` refusal,
/// the queue file's refusal, then its `--notify` refusal.
pub fn prepare(file: &Path, env: &Environment) -> Result<PreparedQueue, Refusal> {
    prepare_at(file, false, env)
}

/// Item 161: `prepare`; `installation`: the installation queue, whose lines name no file and
/// which never goes in the list.
pub fn prepare_at(
    file: &Path,
    installation: bool,
    env: &Environment,
) -> Result<PreparedQueue, Refusal> {
    if let Some(refusal) = session_refusal(SessionCommand::Queue, env) {
        return Err(refusal);
    }
    checks(file, installation)
}

/// The queue file's refusal, then its `--notify` refusal.
fn checks(file: &Path, installation: bool) -> Result<PreparedQueue, Refusal> {
    let source = QueueFile::new();
    let spec = source
        .read(file)
        .map_err(|refused| refused.refusal().clone())?;
    if let Some(refusal) = crate::read::imported(&spec) {
        return Err(refusal);
    }
    let spec = if installation {
        spec.at_installation()
    } else {
        spec
    };
    // Item 070: the queue's own notifier, from the file's one `--notify`, before the lock.
    let notifier = spec
        .flags()
        .iter()
        .find_map(|flag| flag.strip_prefix("--notify="))
        .map(|path| notify_program("shipmaster queue", path).map(|program| program.0))
        .transpose()?;
    Ok(PreparedQueue {
        source,
        spec,
        notifier,
    })
}

impl PreparedQueue {
    /// The handle the signal watcher stops the notify program with; `None` without one.
    pub fn handle(&self) -> Option<QueueHandle> {
        self.notifier
            .clone()
            .map(|notifier| QueueHandle { notifier })
    }

    /// The queue loop (item 030): holds the queue lock, starts each item it can as a child
    /// `program run … --worktree --queue=<file>`, writes each line to `out`; `stop` is the
    /// entry point's signal flag (item 032).
    pub fn run(
        self,
        program: &Path,
        once: bool,
        stop: &dyn QueueStop,
        out: &mut dyn FnMut(&str),
    ) -> Result<QueueEnd, Refusal> {
        let folder = self.spec.folder();
        let held = ItemLockFiles::new(&folder);
        let lock = QueueLockFile::new(&folder);
        let children = ChildProcesses::new(program);
        let facts = GatheredFacts {
            pending: self.notifier.is_some(),
        };
        let mut ports = QueuePorts::new(
            &self.source,
            &facts,
            &held,
            &lock,
            &children,
            &SystemClock,
            &SystemClock,
        )
        .with_base_fetch(&GitBaseFetch)
        .with_stop(stop)
        .with_project_locks(&ProjectLocks)
        .with_wait_lines();
        if let Some(notifier) = &self.notifier {
            ports = ports.with_notifier(notifier);
        }
        queue_loop(&self.spec, once, &ports, out)
    }
}

/// Item 163: each project's queue lock in its git common dir; a project with no path or no
/// git common dir has none.
struct ProjectLocks;
impl ProjectQueueLock for ProjectLocks {
    fn take(
        &self,
        project: &QueueProject,
        file: &Path,
        since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError> {
        let Some(path) = project.path() else {
            return Ok(ProjectLockTake::NoLock);
        };
        match GitCli::new(path).common_dir() {
            Ok(common_dir) => {
                ProjectQueueLockFile::new(&common_dir).take(project.name(), file, since)
            }
            Err(_) => Ok(ProjectLockTake::NoLock),
        }
    }
}

/// The queue's facts: item 028's gathering, without slot probes, through `queue_facts_of`
/// (item 030). Item 070: with `pending`, also the waits `orq pending` lists, read from the
/// same views with no file.
struct GatheredFacts {
    pending: bool,
}
impl QueueFacts for GatheredFacts {
    fn gather(&self, spec: &QueueSpec, extra: &[(String, String)]) -> QueueFactsRead {
        let extra: Vec<(&str, &str)> = extra
            .iter()
            .map(|(project, item)| (project.as_str(), item.as_str()))
            .collect();
        let views = gather_projects(spec, &extra);
        let view = status_view(spec, &views, &[], &[]);
        // Item 122: remove the events of each item this pass sees done, and old session files.
        let done: Vec<String> = view
            .entries()
            .iter()
            .filter(|entry| entry.word() == "done")
            .map(|entry| format!("{}-{}", entry.entry().project(), entry.entry().item()))
            .collect();
        shipmaster_adapter_agent::events::clean(&spec.folder(), &done, SystemTime::now());
        let read = queue_facts_of(&views);
        if self.pending {
            read.with_pending(pending_waits(spec, &view))
        } else {
            read
        }
    }
}

impl PreparedQueue {
    /// Record the checked queue in the home list before taking its lock (item 142); the
    /// stderr line when it cannot be added. It never stops the queue.
    pub fn record(&self, home: Option<&Path>) -> Option<String> {
        // Item 161: the installation queue never goes in the list.
        if self.spec.installation() {
            return None;
        }
        crate::find::record(&self.spec, home)
    }
}

/// Item 143: the result of starting a background queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    Started {
        file: std::path::PathBuf,
        pid: u32,
        log: std::path::PathBuf,
    },
    AlreadyRuns {
        file: std::path::PathBuf,
        pid: Option<u32>,
        since: Option<shipmaster_core::Timestamp>,
    },
}

/// How long `start` looks for the queue's lock, and how far apart (item 143). The wait is
/// measured by the clock, so a slow look does not stretch it.
const WAIT_FOR_LOCK: std::time::Duration = std::time::Duration::from_secs(15);
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(50);

/// `shipmaster start <file>` (item 143): `shipmaster queue`'s checks before its lock, then,
/// unless a queue already holds that lock, `<program> queue <file>` in the background; it
/// returns once that queue holds the lock or ended. `program`: absolute.
pub fn start(file: &Path, program: &Path, env: &Environment) -> Result<Started, Refusal> {
    start_at(file, false, program, env)
}

/// Item 161: `start`; `installation`: the installation queue, started as `<program> queue`
/// with no file, whose texts name no file.
pub fn start_at(
    file: &Path,
    installation: bool,
    program: &Path,
    env: &Environment,
) -> Result<Started, Refusal> {
    if let Some(refusal) = session_refusal(SessionCommand::Start, env) {
        return Err(refusal);
    }
    let prepared = checks(file, installation)?;
    let file = prepared.spec.file().to_path_buf();
    let folder = prepared.spec.folder();
    let log = folder.join("queue.log");
    let refused = |why: &str| start_refusal(&file, &log, why, installation);
    let detail = |e: shipmaster_core::ToolError| match e {
        shipmaster_core::ToolError::Failed { detail, .. } => detail,
        other => format!("{other:?}"),
    };
    let lock = QueueLockFile::new(&folder);
    let already = || {
        let holder = lock.holder();
        Started::AlreadyRuns {
            file: file.clone(),
            pid: holder.map(|h| h.pid),
            since: holder.map(|h| h.since),
        }
    };
    if lock.probe().map_err(|e| refused(&detail(e)))? {
        return Ok(already());
    }
    let before = lock.holder();
    let children = ChildProcesses::new(program);
    let pid = children
        .spawn_queue_of((!installation).then_some(file.as_path()), &log)
        .map_err(|e| refused(&detail(e)))?;
    let deadline = std::time::Instant::now() + WAIT_FOR_LOCK;
    let mut first = true;
    loop {
        if !first {
            let now = std::time::Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep(LOOK_EVERY.min(deadline - now));
        }
        first = false;
        match children.try_wait(pid).map_err(|e| refused(&detail(e)))? {
            Some(ChildExit::Code(0)) => return Ok(Started::Started { file, pid, log }),
            Some(exit) => {
                return if lock.probe() == Ok(true) {
                    Ok(already())
                } else {
                    Err(refused(&format!("pid {pid} ended with {exit}")))
                };
            }
            None => {
                let now = lock.holder();
                if now.is_some_and(|h| h.pid == pid) && now != before {
                    return Ok(Started::Started { file, pid, log });
                }
            }
        }
    }
    Err(refused(&format!(
        "pid {pid} still runs and did not take {} in 15 s",
        folder.join("queue.lock").display()
    )))
}

/// A path as the texts of `start` show it: control characters dropped.
fn shown(path: &Path) -> String {
    path.display()
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// A path as an argument of a command of a `Next:` line.
fn quoted(path: &Path) -> String {
    shipmaster_core::pending_shell_quote(&shown(path))
}

/// `shipmaster <command> <file>`, with no file for the installation queue (item 161).
fn with_file(command: &str, file: &Path, installation: bool) -> String {
    if installation {
        format!("shipmaster {command}")
    } else {
        format!("shipmaster {command} {}", quoted(file))
    }
}

/// A path under the queue's folder in an instruction: quoted for the installation queue.
fn under(path: String, installation: bool) -> String {
    if installation {
        shipmaster_core::pending_shell_quote(&path)
    } else {
        path
    }
}

fn start_refusal(file: &Path, log: &Path, why: &str, installation: bool) -> Refusal {
    let why: String = why.chars().filter(|c| !c.is_control()).collect();
    Refusal::new(
        "shipmaster",
        &format!("shipmaster queue {} did not start", shown(file)),
        &why,
        &format!(
            "read {}, fix the cause, then run {} again",
            under(shown(log), installation),
            with_file("start", file, installation)
        ),
    )
}

/// The two lines of `started`, with no newline at the end (item 143).
pub fn started_text(started: &Started) -> String {
    started_text_at(started, false)
}

/// Item 161: `started_text`; `installation`: the installation queue, whose commands name no
/// file and whose log paths are quoted.
pub fn started_text_at(started: &Started, installation: bool) -> String {
    match started {
        Started::Started { file, pid, log } => format!(
            "shipmaster start: started shipmaster queue {}, pid {pid}, log {}\nNext: {} shows each item and why it waits",
            shown(file),
            shown(log),
            with_file("status", file, installation)
        ),
        Started::AlreadyRuns { file, pid, since } => {
            let path = shown(file);
            let start = with_file("start", file, installation);
            let status = with_file("status", file, installation);
            let queue_log = under(format!("{path}.orq/queue.log"), installation);
            let item_log = under(format!("{path}.orq/logs/<project>-<id>.log"), installation);
            let (head, tail) = match (pid, since) {
                (Some(pid), Some(since)) => (
                    format!(" (pid {pid}, since {since})"),
                    format!(
                        "run {start} again once that queue has ended; if pid {pid} is still that shipmaster queue (ps -p {pid}), kill -INT {pid} stops it (its children keep running)"
                    ),
                ),
                _ => (
                    String::new(),
                    format!("wait for that queue to end, then run {start} again"),
                ),
            };
            format!(
                "shipmaster start: a shipmaster queue already runs on {path}{head}\nNext: {status} shows each item and why it waits; if one says can start for over 2 minutes, read {queue_log} and {item_log}, if they exist, for why it did not start, and fix that; a queue starts an item only once, so {tail}"
            )
        }
    }
}
