//! Item 030: the queue loop and its ports (ADR-004).
use crate::{
    BASE_BRANCH, BaseFetch, BaseState, Clock, EntryState, ProjectFacts, ProjectView, QueueList,
    QueuePlan, QueueProject, QueueSource, QueueSpec, QueueStart, Refusal, StartKind, StartedHere,
    Timestamp, ToolError, WaitReason, WallClock, plan_queue_failing_closed,
};
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;
/// The queue plans at least this often with no other event (spec-05).
pub const QUEUE_TICK: Duration = Duration::from_secs(30);
/// The sleep between two looks at the children (item 030).
pub const QUEUE_POLL: Duration = Duration::from_millis(250);
/// The sleep between two takes of the queue lock (item 030).
pub const QUEUE_LOCK_POLL: Duration = Duration::from_millis(50);
/// The most takes of the queue lock before a refusal (item 030).
pub const QUEUE_LOCK_TRIES: u32 = 20;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildRequest {
    project: String,
    item: String,
    path: PathBuf,
    file: PathBuf,
    flags: Vec<String>,
    log: PathBuf,
}
impl ChildRequest {
    pub fn new(
        project: &str,
        item: &str,
        path: &Path,
        file: &Path,
        flags: &[String],
        log: &Path,
    ) -> Self {
        Self {
            project: project.into(),
            item: item.into(),
            path: path.into(),
            file: file.into(),
            flags: flags.into(),
            log: log.into(),
        }
    }
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn flags(&self) -> &[String] {
        &self.flags
    }
    pub fn log(&self) -> &Path {
        &self.log
    }
    pub fn args(&self) -> Vec<OsString> {
        let mut queue = OsString::from("--queue=");
        queue.push(self.file.as_os_str());
        let mut args: Vec<OsString> = vec![
            "run".into(),
            self.path.clone().into_os_string(),
            self.item.clone().into(),
            "--worktree".into(),
            queue,
        ];
        args.extend(self.flags.iter().map(OsString::from));
        args
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChildExit {
    Code(i32),
    Signal(i32),
}
impl fmt::Display for ChildExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChildExit::Code(code) => write!(f, "exit {code}"),
            ChildExit::Signal(signal) => write!(f, "signal {signal}"),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum QueueEnd {
    Idle,
    Once,
    /// Item 032: stopped by this signal; children keep running.
    Stopped {
        signal: i32,
    },
}
impl QueueEnd {
    /// 0 for `Idle` and `Once`; for `Stopped`, 128 + signal when it is from 1 to 127, else 255.
    pub fn exit_code(&self) -> u8 {
        match self {
            QueueEnd::Idle | QueueEnd::Once => 0,
            QueueEnd::Stopped { signal } => match u8::try_from(*signal) {
                Ok(n @ 1..=127) => 128 + n,
                _ => 255,
            },
        }
    }
}
/// Port: whether the queue was asked to stop (item 032). Never gains a required method.
pub trait QueueStop {
    /// The first SIGINT, SIGTERM or SIGHUP received; None before one. Never blocks.
    fn stopped(&self) -> Option<i32>;
}

/// Port: the queue's children (item 030). Never gains a required method.
pub trait Children {
    fn spawn(&self, request: &ChildRequest) -> Result<u32, ToolError>;
    fn try_wait(&self, pid: u32) -> Result<Option<ChildExit>, ToolError>;
}
#[derive(Debug, Clone, PartialEq)]
pub struct QueueFactsRead {
    facts: Vec<ProjectFacts>,
    problems: Vec<(String, String)>,
    bases: Vec<(String, Result<BaseState, String>)>,
    /// Item 070: the waits `orq pending` lists, when the gatherer read them.
    pending: Option<Vec<crate::PendingWait>>,
}
impl QueueFactsRead {
    /// Item 070: these facts' waits for a person, in `orq pending`'s order.
    pub fn with_pending(mut self, waits: Vec<crate::PendingWait>) -> Self {
        self.pending = Some(waits);
        self
    }
    /// Item 070: the waits `with_pending` gave; `None` when it was not called.
    pub fn pending(&self) -> Option<&[crate::PendingWait]> {
        self.pending.as_deref()
    }
    pub fn new(facts: Vec<ProjectFacts>) -> Self {
        Self {
            facts,
            problems: vec![],
            bases: vec![],
            pending: None,
        }
    }
    pub fn with_base(mut self, project: &str, base: Result<BaseState, String>) -> Self {
        self.bases.push((project.into(), base));
        self
    }
    pub fn bases(&self) -> &[(String, Result<BaseState, String>)] {
        &self.bases
    }
    pub fn with_problem(mut self, project: &str, problem: &str) -> Self {
        self.problems.push((project.into(), problem.into()));
        self
    }
    pub fn facts(&self) -> &[ProjectFacts] {
        &self.facts
    }
    pub fn problems(&self) -> &[(String, String)] {
        &self.problems
    }
    pub fn unread(&self) -> bool {
        !self.problems.is_empty()
    }
}
/// Item 028's `status_view` rule: the facts of each view that has some, and each problem.
/// Item 031: also each view's base read, in order.
pub fn queue_facts_of(views: &[ProjectView]) -> QueueFactsRead {
    let facts = views.iter().filter_map(ProjectView::facts).collect();
    let read = views
        .iter()
        .filter_map(|view| view.problem().map(|problem| (view.name(), problem)))
        .fold(QueueFactsRead::new(facts), |read, (name, problem)| {
            read.with_problem(name, problem)
        });
    views.iter().fold(read, |read, view| {
        match (view.base_state(), view.base_error()) {
            (Some(state), _) => read.with_base(view.name(), Ok(state)),
            (None, Some(error)) => read.with_base(view.name(), Err(error.into())),
            (None, None) => read,
        }
    })
}
/// `orq queue`'s refusal when `marker` is set (item 030).
pub fn queue_session_refusal(marker: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        "shipmaster queue does not run inside an agent session that shipmaster started",
        &format!(
            "{marker} or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session must not start the queue or change what it runs"
        ),
        &format!(
            "run shipmaster queue from your own shell, outside every agent session; if this shell is not one, run unset {marker} ORQ_SESSION, then run shipmaster queue again"
        ),
    )
}
/// Item 143: `shipmaster start`'s refusal when `marker` is set: the queue's, with `start`.
pub fn start_session_refusal(marker: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        "shipmaster start does not run inside an agent session that shipmaster started",
        &format!(
            "{marker} or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session must not start the queue or change what it runs"
        ),
        &format!(
            "run shipmaster start from your own shell, outside every agent session; if this shell is not one, run unset {marker} ORQ_SESSION, then run shipmaster start again"
        ),
    )
}
/// Port: the facts of a queue file's projects, as `orq status` gathers them (item 030).
/// Never gains a required method.
pub trait QueueFacts {
    fn gather(&self, spec: &QueueSpec, extra: &[(String, String)]) -> QueueFactsRead;
}
/// Port: the item locks held now (item 030). Never gains a required method.
pub trait ItemLockList {
    fn held_items(&self) -> Result<Vec<(String, String)>, ToolError>;
}
pub struct QueueLockGuard {
    path: PathBuf,
    release: Option<Box<dyn FnOnce() + Send>>,
}
impl QueueLockGuard {
    pub fn new(path: &Path, release: Box<dyn FnOnce() + Send>) -> Self {
        Self {
            path: path.into(),
            release: Some(release),
        }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for QueueLockGuard {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}
impl fmt::Debug for QueueLockGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueueLockGuard")
            .field("path", &self.path)
            .finish()
    }
}
#[derive(Debug)]
#[non_exhaustive]
pub enum QueueLockTake {
    Taken(QueueLockGuard),
    Held {
        path: PathBuf,
        pid: Option<u32>,
        since: Option<Timestamp>,
    },
}
/// Port: the queue lock `<file>.orq/queue.lock` (item 030). Never gains a required method.
pub trait QueueLock {
    fn take(&self, since: Timestamp) -> Result<QueueLockTake, ToolError>;
}
pub struct QueuePorts<'a> {
    source: &'a dyn QueueSource,
    facts: &'a dyn QueueFacts,
    held: &'a dyn ItemLockList,
    lock: &'a dyn QueueLock,
    children: &'a dyn Children,
    clock: &'a dyn Clock,
    wall: &'a dyn WallClock,
    base_fetch: Option<&'a dyn BaseFetch>,
    stop: Option<&'a dyn QueueStop>,
    notifier: Option<&'a dyn crate::Notifier>,
    wait_lines: bool,
    project_locks: Option<&'a dyn crate::ProjectQueueLock>,
}
impl<'a> QueuePorts<'a> {
    /// Item 163: the queue holds each project's queue lock while its file names it.
    pub fn with_project_locks(mut self, locks: &'a dyn crate::ProjectQueueLock) -> Self {
        self.project_locks = Some(locks);
        self
    }
    /// Item 070: the queue sends a `pending` notice through it for each new wait.
    pub fn with_notifier(mut self, notifier: &'a dyn crate::Notifier) -> Self {
        self.notifier = Some(notifier);
        self
    }
    /// Item 036: the loop prints a line when a Now entry waits for an area or a fact.
    /// Without it, `queue_loop` prints no wait line. Every entry that runs `queue_loop`
    /// (today `orq queue`) calls it; off exists only so the locked core cases of items 030
    /// to 032 keep their exact lines.
    pub fn with_wait_lines(mut self) -> Self {
        self.wait_lines = true;
        self
    }

    pub fn new(
        source: &'a dyn QueueSource,
        facts: &'a dyn QueueFacts,
        held: &'a dyn ItemLockList,
        lock: &'a dyn QueueLock,
        children: &'a dyn Children,
        clock: &'a dyn Clock,
        wall: &'a dyn WallClock,
    ) -> Self {
        Self {
            source,
            facts,
            held,
            lock,
            children,
            clock,
            wall,
            base_fetch: None,
            stop: None,
            notifier: None,
            wait_lines: false,
            project_locks: None,
        }
    }
    pub fn with_stop(mut self, stop: &'a dyn QueueStop) -> Self {
        self.stop = Some(stop);
        self
    }
    pub fn with_base_fetch(mut self, fetch: &'a dyn BaseFetch) -> Self {
        self.base_fetch = Some(fetch);
        self
    }
}

/// The line a queue prints when a start or a watch failed (item 030).
const STOP: &str = "this shipmaster queue starts nothing more";

/// A signal's name in the `stopped by` line (item 032), as `shipmaster-cli`'s `signal_name`.
fn signal_text(signal: i32) -> String {
    match signal {
        1 => "SIGHUP".into(),
        2 => "SIGINT".into(),
        15 => "SIGTERM".into(),
        n => format!("signal {n}"),
    }
}

/// Item 032's last line of a stop; `status`: the `shipmaster status` command of the queue.
fn stopped_line(signal: i32, running: usize, status: &str) -> String {
    format!(
        "shipmaster queue: stopped by {}; it starts nothing more and sends no signal to a child; children this shipmaster queue started still running: {running}; {status} shows what still runs",
        signal_text(signal),
    )
}

/// `shipmaster status` of `spec`'s file; with no file for the installation queue (item 161).
fn status_command(spec: &QueueSpec) -> String {
    if spec.installation() {
        "shipmaster status".to_owned()
    } else {
        format!("shipmaster status {}", shown(spec.file()))
    }
}

/// A path as a line shows it: its `display()` text, control characters dropped but tab.
fn shown(path: &Path) -> String {
    crate::resume::clean(&path.display().to_string())
}

/// One start of this process: alive while its child runs (item 030, choice 7).
struct Started {
    start: QueueStart,
    pid: Option<u32>,
    alive: bool,
    /// Item 069: the wall clock right before its spawn.
    at: Timestamp,
}

/// The loop's state between two plans.
struct Run<'p, 'o> {
    ports: &'p QueuePorts<'p>,
    out: &'o mut dyn FnMut(&str),
    file: PathBuf,
    folder: PathBuf,
    spec: QueueSpec,
    started: Vec<Started>,
    stopping: Option<Refusal>,
    listing_notices: Vec<String>,
    problem_notices: Vec<String>,
    file_notices: Vec<Vec<u8>>,
    waiting_line: Option<String>,
    held: Vec<(String, String)>,
    listing_works: bool,
    gather_works: bool,
    started_in_plan: bool,
    /// Item 031: the last stale-base line printed per project.
    kept: Vec<(String, String)>,
    /// Item 036: the last wait line printed per Now entry, keyed by `(project, item)`.
    waits: Vec<((String, String), String)>,
    /// Item 070: the ids whose notice this process tried, sent or failed.
    notified: Vec<String>,
    /// Item 163: the project locks this queue holds, by the project's name in the file and
    /// the folder it named when taken, so a project whose path changes takes its new lock.
    project_guards: Vec<(String, Option<PathBuf>, QueueLockGuard)>,
    /// Item 163: the projects whose take at this plan gave another queue.
    other_queues: Vec<(String, crate::OtherQueue)>,
    /// Item 163: whether a take at this plan failed.
    takes_work: bool,
    lock_notices: Vec<String>,
}

impl Run<'_, '_> {
    fn line(&mut self, text: &str) {
        (self.out)(text);
    }

    /// Item 032: a check of the stop port; `Some(signal)` once the queue was asked to stop.
    fn check(&self) -> Option<i32> {
        self.ports.stop.and_then(QueueStop::stopped)
    }

    /// Item 032, the stop: one last look at each watched child, a `keeps running` line for
    /// each that runs, and the `stopped by` line.
    fn halt(&mut self, signal: i32) -> QueueEnd {
        let mut running: Vec<(String, String, u32)> = Vec::new();
        for index in 0..self.started.len() {
            if !self.started[index].alive {
                continue;
            }
            let Some(pid) = self.started[index].pid else {
                continue;
            };
            let project = self.started[index].start.project().to_string();
            let item = self.started[index].start.item().to_string();
            match self.ports.children.try_wait(pid) {
                Ok(Some(exit)) => {
                    self.started[index].alive = false;
                    let log = self.log(&project, &item);
                    self.line(&format!(
                        "shipmaster queue: {project} {item} ended with {exit}, pid {pid}, log {}",
                        shown(&log)
                    ));
                }
                Ok(None) | Err(_) => running.push((project, item, pid)),
            }
        }
        for (project, item, pid) in &running {
            let log = self.log(project, item);
            self.line(&format!(
                "shipmaster queue: {project} {item} keeps running, pid {pid}, log {}",
                shown(&log)
            ));
        }
        let text = stopped_line(signal, running.len(), &status_command(&self.spec));
        self.line(&text);
        QueueEnd::Stopped { signal }
    }

    fn log(&self, project: &str, item: &str) -> PathBuf {
        crate::paths::join(&self.folder, format!("logs/{project}-{item}.log"))
    }

    fn alive(&self) -> usize {
        self.started.iter().filter(|s| s.alive).count()
    }

    fn stop(&mut self, refusal: Refusal) {
        if self.stopping.is_none() {
            self.stopping = Some(refusal);
        }
    }

    fn next_line(&self) -> String {
        format!(
            "fix what the Why line says; {} shows what still runs; then run shipmaster queue again",
            status_command(&self.spec)
        )
    }

    /// Item 163, step 0: lets go of each project the file no longer names (by its name and
    /// its folder), then takes the lock of each project it names that this queue does not hold.
    fn take_projects(&mut self) {
        let Some(locks) = self.ports.project_locks else {
            return;
        };
        let named = |name: &str, path: Option<&Path>, projects: &[QueueProject]| {
            projects
                .iter()
                .any(|p| p.name() == name && p.path() == path)
        };
        let projects = self.spec.projects().to_vec();
        self.project_guards
            .retain(|(p, path, _)| named(p, path.as_deref(), &projects));
        self.other_queues.clear();
        let mut notices = Vec::new();
        for project in projects {
            if self
                .project_guards
                .iter()
                .any(|(p, path, _)| p == project.name() && path.as_deref() == project.path())
            {
                continue;
            }
            match locks.take(&project, &self.file, self.ports.wall.now()) {
                Ok(crate::ProjectLockTake::Taken(guard)) => {
                    self.project_guards.push((
                        project.name().into(),
                        project.path().map(Path::to_path_buf),
                        guard,
                    ));
                }
                Ok(crate::ProjectLockTake::Other(other)) => {
                    self.other_queues.push((project.name().into(), other));
                }
                Ok(_) => {}
                Err(e) => notices.push(format!(
                    "shipmaster queue: project {} cannot be read: its queue lock cannot be taken: {}; nothing fresh starts while it cannot",
                    project.name(),
                    crate::status::tool(&e)
                )),
            }
        }
        self.takes_work = notices.is_empty();
        if self.takes_work {
            self.lock_notices.clear();
        }
        for text in notices {
            if !self.lock_notices.contains(&text) {
                self.line(&text);
                self.lock_notices.push(text);
            }
        }
    }

    /// Item 163: the gathered facts with this plan's takes applied.
    fn facts(&self, read: &QueueFactsRead) -> Vec<ProjectFacts> {
        read.facts()
            .iter()
            .map(
                |facts| match self.other_queues.iter().find(|(p, _)| p == facts.project()) {
                    Some((_, other)) => facts.clone().with_other_queue(other.clone()),
                    None => facts.clone(),
                },
            )
            .collect()
    }

    /// Step 2's plan: list, gather, plan, start. `Err(signal)` when a check saw a stop.
    fn plan(&mut self) -> Result<(), i32> {
        let ports = self.ports;
        // 0. Item 163: the project locks.
        self.take_projects();
        if let Some(signal) = self.check() {
            return Err(signal);
        }
        // 1. The held item locks.
        let listed = ports.held.held_items();
        if let Some(signal) = self.check() {
            return Err(signal);
        }
        match listed {
            Ok(list) => {
                self.held = list;
                self.listing_works = true;
                self.listing_notices.clear();
            }
            Err(e) => {
                self.held = Vec::new();
                self.listing_works = false;
                let text = format!(
                    "shipmaster queue: item locks cannot be listed: {}; nothing fresh starts and this shipmaster queue does not end while they cannot",
                    crate::status::tool(&e)
                );
                if !self.listing_notices.contains(&text) {
                    self.line(&text);
                    self.listing_notices.push(text);
                }
            }
        }
        // 2. The facts.
        let read = ports.facts.gather(&self.spec, &self.held);
        if let Some(signal) = self.check() {
            return Err(signal);
        }
        self.gather_works = read.problems().is_empty() && self.takes_work;
        if self.gather_works {
            self.problem_notices.clear();
        }
        for (project, problem) in read.problems() {
            let text = format!(
                "shipmaster queue: project {project} cannot be read: {problem}; nothing fresh starts while it cannot"
            );
            if !self.problem_notices.contains(&text) {
                self.line(&text);
                self.problem_notices.push(text);
            }
        }
        // 3. The plan.
        let started_here: Vec<StartedHere> = self
            .started
            .iter()
            .map(|s| StartedHere::new(s.start.clone(), s.alive).with_at(s.at))
            .collect();
        let unread = read.unread() || !self.listing_works || !self.takes_work;
        let facts = self.facts(&read);
        let mut plan = plan_queue_failing_closed(
            self.spec.entries(),
            self.spec.projects(),
            &facts,
            &self.spec.limits(),
            &started_here,
            unread,
        );
        // Item 031: the stale-base gate.
        if let Some(fetch) = ports.base_fetch
            && self.stopping.is_none()
        {
            self.base_lines(&read, &plan);
            plan = self.base_gate(fetch, &read, &facts, plan, &started_here, unread)?;
        }
        // 4. The starts.
        self.started_in_plan = false;
        for start in plan.starts() {
            if let Some(signal) = self.check() {
                return Err(signal);
            }
            let (project, item) = (start.project().to_string(), start.item().to_string());
            let log = self.log(&project, &item);
            let path = self
                .spec
                .projects()
                .iter()
                .find(|p| p.name() == project)
                .and_then(|p| p.path().map(Path::to_path_buf));
            // Item 069: each start's time, so a later `retry` can pass it (step 10).
            let at = ports.wall.now();
            let spawned = match &path {
                None => Err(format!(
                    "the queue file gives no path for project {project}"
                )),
                Some(path) => ports
                    .children
                    .spawn(&ChildRequest::new(
                        &project,
                        &item,
                        path,
                        &self.file,
                        self.spec.flags(),
                        &log,
                    ))
                    .map_err(|e| crate::status::tool(&e)),
            };
            self.started_in_plan = true;
            match spawned {
                Ok(pid) => {
                    let kind = match start.kind() {
                        StartKind::Fresh => "fresh",
                        StartKind::Resume => "resume",
                    };
                    let text = format!(
                        "shipmaster queue: started {project} {item} ({kind}), pid {pid}, log {}",
                        shown(&log)
                    );
                    self.line(&text);
                    self.started.push(Started {
                        start: start.clone(),
                        pid: Some(pid),
                        alive: true,
                        at,
                    });
                }
                Err(why) => {
                    self.line(&format!(
                        "shipmaster queue: {project} {item} cannot start: {why}; {STOP}"
                    ));
                    self.started.push(Started {
                        start: start.clone(),
                        pid: None,
                        alive: false,
                        at,
                    });
                    let next = self.next_line();
                    self.stop(Refusal::new(
                        "shipmaster",
                        &format!(
                            "shipmaster queue stopped starting items: it could not start {project} {item}"
                        ),
                        &why,
                        &next,
                    ));
                    break;
                }
            }
        }
        // 2.5. Item 036: the wait lines.
        if ports.wait_lines && !unread && self.stopping.is_none() {
            self.wait_lines(&plan);
        }
        // 2.6. Item 070: the notices.
        self.notices(&read)
    }

    /// Item 070, step 2.6: one `pending` notice per new wait the facts list, once per id in
    /// this process. A failed notice is one line and changes nothing else.
    fn notices(&mut self, read: &QueueFactsRead) -> Result<(), i32> {
        let Some(notifier) = self.ports.notifier else {
            return Ok(());
        };
        let Some(waits) = read.pending() else {
            return Ok(());
        };
        let mut sent = false;
        for wait in waits {
            if !wait.notified() || self.notified.iter().any(|id| id == wait.id()) {
                continue;
            }
            if let Some(signal) = self.check() {
                return Err(signal);
            }
            sent = true;
            let id = wait.id().to_owned();
            self.notified.push(id.clone());
            let shown_id = crate::resume::clean(&id);
            match notifier.notify(&crate::Notice::pending(&id)) {
                Ok(()) => self.line(&format!("shipmaster queue: notified pending {shown_id}")),
                Err(error) => {
                    let why = match error {
                        ToolError::Failed { detail, .. }
                        | ToolError::TimedOut { detail, .. }
                        | ToolError::Cancelled { detail, .. } => detail,
                        ToolError::Missing { program } => {
                            format!("shipmaster queue starts {program} and could not find it")
                        }
                        ToolError::Refused(refusal) => {
                            refusal.text().lines().next().unwrap_or_default().to_owned()
                        }
                    };
                    self.line(&format!(
                        "shipmaster queue: notify of {shown_id} failed: {}",
                        crate::resume::clean(&why)
                    ));
                }
            }
        }
        // A signal that came during the last notice stops the queue too, before `--once`
        // could end with success.
        if sent && let Some(signal) = self.check() {
            return Err(signal);
        }
        Ok(())
    }

    /// Item 036, step 2.5: one line per Now entry that waits for an area or a fact, printed
    /// again only when its text changes; an entry that prints no line in this plan is forgotten.
    fn wait_lines(&mut self, plan: &QueuePlan) {
        let mut now: Vec<((String, String), String)> = Vec::new();
        for planned in plan.entries() {
            let entry = planned.entry();
            if entry.list() != QueueList::Now {
                continue;
            }
            let EntryState::Waits(reason) = planned.state() else {
                continue;
            };
            if !matches!(
                reason,
                WaitReason::AreaHeld { .. }
                    | WaitReason::NoFacts
                    | WaitReason::UnknownProject
                    | WaitReason::Card { .. }
                    | WaitReason::OtherQueue(_)
            ) {
                continue;
            }
            let Some(text) = crate::status::wait_reason_text(reason) else {
                continue;
            };
            let key = (entry.project().to_string(), entry.item().to_string());
            if now.iter().any(|(k, _)| *k == key) {
                continue;
            }
            let line = crate::resume::clean(&format!(
                "shipmaster queue: {} {} {text}",
                entry.project(),
                entry.item()
            ));
            now.push((key, line));
        }
        self.waits.retain(|(k, _)| now.iter().any(|(n, _)| n == k));
        for (key, line) in now {
            if self.waits.iter().any(|(k, l)| *k == key && *l == line) {
                continue;
            }
            self.line(&line);
            self.waits.retain(|(k, _)| *k != key);
            self.waits.push((key, line));
        }
    }

    /// Item 031: prints `text` for `project` unless it is the last one printed for it.
    fn base_line(&mut self, project: &str, text: String) {
        if self
            .kept
            .iter()
            .any(|(p, kept)| p == project && *kept == text)
        {
            return;
        }
        self.line(&text);
        self.forget(project);
        self.kept.push((project.into(), text));
    }

    fn forget(&mut self, project: &str) {
        self.kept.retain(|(p, _)| p != project);
    }

    fn project_path(&self, project: &str) -> String {
        self.spec
            .projects()
            .iter()
            .find(|p| p.name() == project)
            .and_then(QueueProject::path)
            .map(shown)
            .unwrap_or_default()
    }

    fn stale_line(&self, project: &str, n: u32) -> String {
        format!(
            "shipmaster queue: project {project} waits for its base: main is {} behind the last fetched origin/main; nothing fresh starts in {project} until git -C {} pull --ff-only",
            crate::stale_base::commits(n),
            self.project_path(project)
        )
    }

    fn unread_line(project: &str, e: &str) -> String {
        format!(
            "shipmaster queue: project {project} waits for its base: {e}; nothing fresh starts in {project} until it can be read"
        )
    }

    /// Item 031, step 2a: the lines the gathered bases give.
    fn base_lines(&mut self, read: &QueueFactsRead, plan: &QueuePlan) {
        for (project, base) in read.bases() {
            let waits = plan.entries().iter().any(|planned| {
                planned.entry().project() == project
                    && matches!(planned.state(), EntryState::Waits(WaitReason::StaleBase))
            });
            match base {
                Ok(BaseState::Behind(n)) if waits => {
                    let text = self.stale_line(project, *n);
                    self.base_line(project, text);
                }
                Err(e) if waits => self.base_line(project, Self::unread_line(project, e)),
                _ if waits => {}
                Ok(BaseState::Current | BaseState::NoOrigin) => self.forget(project),
                _ => {}
            }
        }
    }

    /// Item 031, step 3a: fetches the projects of the plan's fresh starts, plans again
    /// while a fetch holds one, and returns the last plan. `Err(signal)` when a check saw a
    /// stop (item 032).
    fn base_gate(
        &mut self,
        fetch: &dyn BaseFetch,
        read: &QueueFactsRead,
        gathered: &[ProjectFacts],
        mut plan: QueuePlan,
        started_here: &[StartedHere],
        unread: bool,
    ) -> Result<QueuePlan, i32> {
        let base_of = |project: &str| {
            read.bases()
                .iter()
                .find(|(p, _)| p == project)
                .map(|(_, base)| base.clone())
        };
        let mut fetched: Vec<String> = Vec::new();
        let mut stale: Vec<String> = Vec::new();
        let mut failed: Vec<(String, String)> = Vec::new();
        loop {
            let mut todo: Vec<String> = Vec::new();
            for start in plan.starts() {
                let project = start.project();
                if start.kind() != StartKind::Fresh
                    || todo.iter().any(|p| p == project)
                    || fetched.iter().any(|p| p == project)
                    || base_of(project) == Some(Ok(BaseState::NoOrigin))
                {
                    continue;
                }
                todo.push(project.to_string());
            }
            if todo.is_empty() {
                break;
            }
            let mut added = false;
            for project in todo {
                fetched.push(project.clone());
                let Some(queued) = self
                    .spec
                    .projects()
                    .iter()
                    .find(|p| p.name() == project)
                    .cloned()
                else {
                    continue;
                };
                if let Some(signal) = self.check() {
                    return Err(signal);
                }
                let fetched_base = fetch.fetch(&queued, BASE_BRANCH);
                if let Some(signal) = self.check() {
                    return Err(signal);
                }
                match fetched_base {
                    Ok(BaseState::Behind(n)) => {
                        let text = self.stale_line(&project, n);
                        self.base_line(&project, text);
                        stale.push(project);
                        added = true;
                    }
                    Ok(BaseState::Current | BaseState::NoOrigin) => self.forget(&project),
                    Ok(_) => {
                        let text = Self::unread_line(&project, "origin/main was never fetched");
                        self.base_line(&project, text);
                        stale.push(project);
                        added = true;
                    }
                    Err(e) if matches!(&e, ToolError::Failed { what, .. } | ToolError::TimedOut { what, .. } | ToolError::Cancelled { what, .. } if what == "git fetch") =>
                    {
                        let why = crate::status::tool(&e);
                        match base_of(&project) {
                            None | Some(Ok(BaseState::NotFetched)) => {
                                let text = format!(
                                    "shipmaster queue: project {project} waits for its base: origin/main was never fetched, and {why}; nothing fresh starts in {project} until a fetch works"
                                );
                                self.base_line(&project, text);
                                stale.push(project);
                                added = true;
                            }
                            _ => failed.push((project, why)),
                        }
                    }
                    Err(e) => {
                        let text = Self::unread_line(&project, &crate::status::tool(&e));
                        self.base_line(&project, text);
                        stale.push(project);
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
            let mut facts = gathered.to_vec();
            facts.extend(
                stale
                    .iter()
                    .map(|project| ProjectFacts::new(project).with_stale_base()),
            );
            plan = plan_queue_failing_closed(
                self.spec.entries(),
                self.spec.projects(),
                &facts,
                &self.spec.limits(),
                started_here,
                unread,
            );
        }
        if !failed.is_empty() {
            let parts: Vec<String> = failed
                .iter()
                .map(|(project, why)| format!("{project}: {why}"))
                .collect();
            self.line(&format!(
                "shipmaster queue: cannot fetch origin main; the last fetched origin/main decides, and main is not behind it: {}",
                parts.join("; ")
            ));
        }
        Ok(plan)
    }

    /// Step 4.1: one look at each alive child, in start order; true when one ended.
    fn look(&mut self) -> bool {
        let mut ended = false;
        for index in 0..self.started.len() {
            if !self.started[index].alive {
                continue;
            }
            let Some(pid) = self.started[index].pid else {
                continue;
            };
            let project = self.started[index].start.project().to_string();
            let item = self.started[index].start.item().to_string();
            match self.ports.children.try_wait(pid) {
                Ok(None) => {}
                Ok(Some(exit)) => {
                    self.started[index].alive = false;
                    ended = true;
                    let log = self.log(&project, &item);
                    self.line(&format!(
                        "shipmaster queue: {project} {item} ended with {exit}, pid {pid}, log {}",
                        shown(&log)
                    ));
                }
                Err(e) => {
                    self.started[index].alive = false;
                    let why = crate::status::tool(&e);
                    self.line(&format!(
                        "shipmaster queue: {project} {item} cannot be watched: {why}; pid {pid} may still run; {STOP}"
                    ));
                    let next = self.next_line();
                    self.stop(Refusal::new(
                        "shipmaster",
                        &format!(
                            "shipmaster queue stopped starting items: it cannot watch {project} {item} (pid {pid})"
                        ),
                        &why,
                        &next,
                    ));
                }
            }
        }
        ended
    }

    /// Step 4.2: reads the file again; plans when it is valid. True when it planned;
    /// `Err(signal)` when the plan saw a stop (item 032).
    fn read_again(&mut self) -> Result<bool, i32> {
        let (key, refusal) = match self.ports.source.read(&self.file) {
            Ok(new) if new.file() == self.file => {
                self.file_notices.clear();
                // Item 161: the installation queue stays one when the file is read again.
                self.spec = if self.spec.installation() {
                    new.at_installation()
                } else {
                    new
                };
                self.plan()?;
                return Ok(true);
            }
            Ok(new) => {
                let refusal = Refusal::new(
                    "shipmaster",
                    &format!(
                        "queue file {} now resolves to {}",
                        shown(&self.file),
                        shown(new.file())
                    ),
                    &format!(
                        "this shipmaster queue keeps its locks and logs in {}",
                        shown(&self.folder)
                    ),
                    &format!(
                        "put {} back as it was, or stop this shipmaster queue and run shipmaster queue {}",
                        shown(&self.file),
                        shown(new.file())
                    ),
                );
                (refusal.text().as_bytes().to_vec(), refusal)
            }
            Err(refused) => {
                let key = match refused.content() {
                    Some(content) => content.to_vec(),
                    None => refused.refusal().text().as_bytes().to_vec(),
                };
                (key, refused.refusal().clone())
            }
        };
        if !self.file_notices.contains(&key) {
            self.file_notices.push(key);
            let alive = self.alive();
            self.line(&format!(
                "shipmaster queue: {} cannot be used now; nothing new starts until it reads again; children still running: {alive}",
                shown(&self.file)
            ));
            for line in refusal.text().lines() {
                self.line(line);
            }
        }
        Ok(false)
    }

    /// Step 4's idle check, right after a plan: true when the queue is done.
    fn idle(&mut self) -> bool {
        if self.alive() > 0 || !self.gather_works || !self.listing_works || self.started_in_plan {
            return false;
        }
        let status = status_command(&self.spec);
        if self.held.is_empty() {
            self.line(&format!(
                "shipmaster queue: done: no child runs, no item lock is held, and nothing in Now can start that this shipmaster queue has not started already; {status} says why the others wait"
            ));
            return true;
        }
        let pairs: Vec<String> = self.held.iter().map(|(p, i)| format!("{p}/{i}")).collect();
        let text = format!(
            "shipmaster queue: waiting for item locks: {}; {status} shows their holders",
            pairs.join(", ")
        );
        if self.waiting_line.as_ref() != Some(&text) {
            self.line(&text);
            self.waiting_line = Some(text);
        }
        false
    }
}

/// Step 1's outcome without a refusal: the guard, or a stop seen before a take (item 032).
enum LockTaken {
    Guard(QueueLockGuard),
    Stopped(i32),
}

/// Step 1: up to [`QUEUE_LOCK_TRIES`] takes of the queue lock.
fn take_queue_lock(spec: &QueueSpec, ports: &QueuePorts<'_>) -> Result<LockTaken, Refusal> {
    let file = shown(spec.file());
    let folder = spec.folder();
    let mut previous: Option<u32> = None;
    let mut take = 0;
    loop {
        take += 1;
        if take > 1 {
            ports.clock.sleep(QUEUE_LOCK_POLL);
        }
        if let Some(signal) = ports.stop.and_then(QueueStop::stopped) {
            return Ok(LockTaken::Stopped(signal));
        }
        let last = take >= QUEUE_LOCK_TRIES;
        match ports.lock.take(ports.wall.now()) {
            Ok(QueueLockTake::Taken(guard)) => return Ok(LockTaken::Guard(guard)),
            Ok(QueueLockTake::Held {
                path,
                pid: Some(pid),
                since,
            }) => {
                if previous == Some(pid) || last {
                    let what = match since {
                        Some(since) => {
                            format!(
                                "another shipmaster queue runs on {file} (pid {pid}, since {since})"
                            )
                        }
                        None => format!("another shipmaster queue runs on {file} (pid {pid})"),
                    };
                    return Err(Refusal::new(
                        "shipmaster",
                        &what,
                        &format!(
                            "one shipmaster queue per queue file; it holds {}",
                            shown(&path)
                        ),
                        &format!(
                            "wait for it to end, or, if pid {pid} is still that shipmaster queue (ps -p {pid}), stop it with kill -INT {pid} (its children keep running), then run shipmaster queue again"
                        ),
                    ));
                }
                previous = Some(pid);
            }
            Ok(other) => {
                previous = None;
                if last {
                    let path = match other {
                        QueueLockTake::Held { path, .. } => path,
                        _ => crate::paths::join(&folder, "queue.lock"),
                    };
                    return Err(Refusal::new(
                        "shipmaster",
                        &format!("another shipmaster queue runs on {file}"),
                        &format!(
                            "one shipmaster queue per queue file; it holds {}, whose holder is not written yet or is not a line shipmaster wrote",
                            shown(&path)
                        ),
                        "wait for it to end, then run shipmaster queue again",
                    ));
                }
            }
            // Item 164: a refusal of the port (an imported file) ends the queue as it is.
            Err(ToolError::Refused(refusal)) => return Err(refusal),
            Err(e) => {
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("the queue lock of {file} cannot be taken"),
                    &crate::status::tool(&e),
                    &format!(
                        "fix what the Why line says (shipmaster keeps its queue lock and its logs in {}), then run shipmaster queue again",
                        shown(&folder)
                    ),
                ));
            }
        }
    }
}

/// `orq queue`'s loop (item 030): `Ok(end)` for `end.exit_code()`, `Err` for a three-line
/// refusal and exit 1.
pub fn queue_loop(
    spec: &QueueSpec,
    once: bool,
    ports: &QueuePorts<'_>,
    out: &mut dyn FnMut(&str),
) -> Result<QueueEnd, Refusal> {
    let _guard = match take_queue_lock(spec, ports)? {
        LockTaken::Guard(guard) => guard,
        LockTaken::Stopped(signal) => {
            out(&stopped_line(signal, 0, &status_command(spec)));
            return Ok(QueueEnd::Stopped { signal });
        }
    };
    let mut run = Run {
        ports,
        out,
        file: spec.file().to_path_buf(),
        folder: spec.folder(),
        spec: spec.clone(),
        started: Vec::new(),
        stopping: None,
        listing_notices: Vec::new(),
        problem_notices: Vec::new(),
        file_notices: Vec::new(),
        waiting_line: None,
        held: Vec::new(),
        listing_works: false,
        gather_works: false,
        started_in_plan: false,
        kept: Vec::new(),
        waits: Vec::new(),
        notified: Vec::new(),
        project_guards: Vec::new(),
        other_queues: Vec::new(),
        takes_work: true,
        lock_notices: Vec::new(),
    };
    if let Err(signal) = run.plan() {
        return Ok(run.halt(signal));
    }
    if once {
        while run.alive() > 0 {
            if let Some(signal) = run.check() {
                return Ok(run.halt(signal));
            }
            ports.clock.sleep(QUEUE_POLL);
            if let Some(signal) = run.check() {
                return Ok(run.halt(signal));
            }
            run.look();
        }
        if let Some(refusal) = run.stopping.take() {
            return Err(refusal);
        }
        run.line(
            "shipmaster queue: done (--once): every child this shipmaster queue started has ended",
        );
        return Ok(QueueEnd::Once);
    }
    let tick = QUEUE_TICK.as_millis() / QUEUE_POLL.as_millis();
    let mut sleeps: u128 = 0;
    let mut planned = true;
    loop {
        if let Some(signal) = run.check() {
            return Ok(run.halt(signal));
        }
        if run.stopping.is_some()
            && run.alive() == 0
            && let Some(refusal) = run.stopping.take()
        {
            return Err(refusal);
        }
        if planned && run.stopping.is_none() && run.idle() {
            return Ok(QueueEnd::Idle);
        }
        ports.clock.sleep(QUEUE_POLL);
        sleeps += 1;
        if let Some(signal) = run.check() {
            return Ok(run.halt(signal));
        }
        let ended = run.look();
        planned = false;
        if run.stopping.is_none() && (ended || sleeps >= tick) {
            sleeps = 0;
            match run.read_again() {
                Ok(again) => planned = again,
                Err(signal) => return Ok(run.halt(signal)),
            }
        }
    }
}
