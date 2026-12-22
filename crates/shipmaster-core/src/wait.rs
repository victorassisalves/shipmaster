//! Item 144: `shipmaster wait`, which follows one item until it needs someone. One fixed
//! table says when to return; time is counted, not read from the clock.
use crate::resume::clean;
use crate::{
    Clock, ItemLockState, ItemStatus, PendingCommand, ProjectView, Refusal, StatusEntry,
    StatusView, WallClock, pending_shell_quote,
};
use std::time::Duration;

/// How long the wait sleeps between two reads.
pub const WAIT_POLL: Duration = Duration::from_secs(5);
/// The least and the most one turn counts, in milliseconds.
const TURN_MIN: i64 = 5_000;
const TURN_MAX: i64 = 60_000;
/// Row 9: how long a queue gets to start an item that can start.
const QUEUE_GRACE: i64 = 120_000;
/// Failed reads in a row that end the wait.
const FAILED_READS: u32 = 12;

/// What `wait` follows.
pub struct WaitRequest<'a> {
    pub project: &'a str,
    pub item: &'a str,
    pub typed_file: bool,
    pub after_merge: bool,
    pub minutes: u32,
}
/// One good read: the view `status` gives, and whether a queue runs on the file.
pub struct WaitRead {
    pub view: StatusView,
    pub queue_runs: bool,
}
/// Why the wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WaitEnd {
    Done,
    ReadyToMerge,
    NeedsPerson,
    Stopped,
    StillGoing,
}
impl WaitEnd {
    /// 0, 10, 11, 12 and 20.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::ReadyToMerge => 10,
            Self::NeedsPerson => 11,
            Self::Stopped => 12,
            Self::StillGoing => 20,
        }
    }
}
/// The end and its two lines, with no final newline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waited {
    pub end: WaitEnd,
    pub text: String,
}

/// The rows of the table that end the wait only when they match twice in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Twice {
    Person,
    StaleOrUnread,
    NoQueue,
    OtherWait,
    Unread,
    Unknown,
}
/// What one good read shows.
enum Row {
    /// Rows 1 and 4: an end at once.
    Now(WaitEnd),
    /// Rows 2 and 3: a run goes on.
    Running,
    /// Row 8: a full queue is waited for.
    Full,
    /// Row 9: a queue runs and the item can start.
    QueueCanStart,
    Twice(Twice),
}

/// The item and its entry in a view.
struct Seen<'v> {
    view: &'v StatusView,
    project: Option<&'v ProjectView>,
    item: Option<&'v ItemStatus>,
    entry: Option<&'v StatusEntry>,
}
impl<'v> Seen<'v> {
    fn new(view: &'v StatusView, request: &WaitRequest<'_>) -> Self {
        let project = view.projects().iter().find(|p| p.name() == request.project);
        Self {
            view,
            project,
            item: project.and_then(|p| p.items().iter().find(|i| i.id() == request.item)),
            entry: view.entries().iter().find(|e| {
                e.entry().project() == request.project && e.entry().item() == request.item
            }),
        }
    }
    fn lock_held(&self) -> bool {
        self.item
            .and_then(ItemStatus::item_lock)
            .is_some_and(ItemLockState::held)
    }
    fn row(&self, request: &WaitRequest<'_>, queue_runs: bool) -> Row {
        let step = self.item.and_then(ItemStatus::step);
        if self.lock_held() {
            return match step {
                Some(crate::RunStep::MergeWait) if !request.after_merge => {
                    Row::Now(WaitEnd::ReadyToMerge)
                }
                _ => Row::Running,
            };
        }
        let Some(entry) = self.entry else {
            let locked = self.item.is_some_and(|i| {
                i.run_lock().is_some()
                    || i.run_lock_error().is_some()
                    || i.item_lock_error().is_some()
            });
            return if locked {
                Row::Running
            } else if self.project.and_then(ProjectView::problem).is_some() {
                Row::Twice(Twice::Unread)
            } else {
                Row::Twice(Twice::Unknown)
            };
        };
        let capacity = matches!(
            entry.reason(),
            Some("area_held" | "project_limit" | "overall_limit")
        );
        match entry.word() {
            "running" => Row::Running,
            "done" => Row::Now(WaitEnd::Done),
            "waits_for_person" => Row::Twice(Twice::Person),
            "waits" if matches!(entry.reason(), Some("stale_base" | "project_unread")) => {
                Row::Twice(Twice::StaleOrUnread)
            }
            "can_start" if queue_runs => Row::QueueCanStart,
            "waits" if capacity && queue_runs => Row::Full,
            "can_start" => Row::Twice(Twice::NoQueue),
            "waits" if capacity => Row::Twice(Twice::NoQueue),
            _ => Row::Twice(Twice::OtherWait),
        }
    }
}

/// Follows the item: reads, decides by the table, sleeps [`WAIT_POLL`], and reads again.
/// `read`'s `Err` is a failed read: the first one, or the 12th in a row, ends the wait with
/// it. `pr` gives the PR number, and is called once, for exit 10 only.
pub fn wait_loop(
    request: &WaitRequest<'_>,
    read: &mut dyn FnMut() -> Result<WaitRead, Refusal>,
    pr: &dyn Fn(&StatusView) -> Option<u64>,
    clock: &dyn Clock,
    wall: &dyn WallClock,
) -> Result<Waited, Refusal> {
    let limit = i64::from(request.minutes) * 60_000;
    let (mut counted, mut slept) = (0i64, 0i64);
    let mut last_wall: Option<i64> = None;
    let mut failed = 0u32;
    let mut first = true;
    let mut before: Option<Twice> = None;
    let mut queue_since: Option<i64> = None;
    loop {
        let now = i64::try_from(wall.now().unix_millis()).unwrap_or(i64::MAX);
        if let Some(last) = last_wall {
            let moved = now.saturating_sub(last);
            counted += moved.clamp(TURN_MIN, TURN_MAX);
            slept += (moved - TURN_MAX).max(0);
        }
        last_wall = Some(now);
        let got = read();
        let was_first = std::mem::replace(&mut first, false);
        let good = match got {
            Ok(good) => good,
            Err(refusal) => {
                failed += 1;
                if was_first || failed >= FAILED_READS {
                    return Err(refusal);
                }
                before = None;
                queue_since = None;
                clock.sleep(WAIT_POLL);
                continue;
            }
        };
        failed = 0;
        let seen = Seen::new(&good.view, request);
        let row = seen.row(request, good.queue_runs);
        let texts = Texts {
            request,
            seen: &seen,
            slept,
        };
        let mut unconfirmed = None;
        match row {
            Row::Now(WaitEnd::ReadyToMerge) => {
                return Ok(texts.ready(pr(&good.view)));
            }
            Row::Now(end) => return Ok(texts.done(end)),
            Row::Twice(kind) if before == Some(kind) => {
                return texts.twice(kind, good.queue_runs);
            }
            Row::Twice(kind) => unconfirmed = Some(kind),
            Row::QueueCanStart => {
                let since = *queue_since.get_or_insert(counted);
                if counted - since >= QUEUE_GRACE {
                    return Ok(texts.stopped(true, false));
                }
            }
            Row::Running | Row::Full => {}
        }
        if !matches!(row, Row::QueueCanStart) {
            queue_since = None;
        }
        before = unconfirmed;
        if counted >= limit {
            return Ok(texts.still(unconfirmed, matches!(row, Row::Running)));
        }
        clock.sleep(WAIT_POLL);
    }
}

/// The two lines of each end.
struct Texts<'a> {
    request: &'a WaitRequest<'a>,
    seen: &'a Seen<'a>,
    slept: i64,
}
impl Texts<'_> {
    fn head(&self) -> String {
        format!("{} {}", self.request.project, self.request.item)
    }
    fn file(&self) -> String {
        self.seen.view.file().display().to_string()
    }
    fn folder(&self) -> String {
        self.seen.view.folder().display().to_string()
    }
    fn log(&self) -> String {
        self.path(format!(
            "{}/logs/{}-{}.log",
            self.folder(),
            self.request.project,
            self.request.item
        ))
    }
    /// Item 153: a path under the queue's folder as an instruction shows it, quoted for the
    /// installation queue.
    fn path(&self, path: String) -> String {
        if self.seen.view.installation() {
            pending_shell_quote(&path)
        } else {
            path
        }
    }
    /// Item 153: `shipmaster <command> <file>`, with no file for the installation queue.
    fn with_file(&self, command: &str) -> String {
        let file = self.file();
        if self.seen.view.installation() {
            self.command(&[command])
        } else {
            self.command(&[command, &file])
        }
    }
    fn command(&self, args: &[&str]) -> String {
        let mut argv = vec!["shipmaster"];
        argv.extend_from_slice(args);
        PendingCommand::new(&argv).text()
    }
    fn status(&self) -> &str {
        self.seen.entry.map_or("", StatusEntry::text)
    }
    /// The two lines, the sleep clause last on the first, control characters but a tab dropped.
    fn waited(&self, end: WaitEnd, first: String, next: &str) -> Waited {
        let mut first = first;
        if self.slept > TURN_MAX {
            first.push_str(&format!(
                "; the clock moved {} min more, so this machine probably slept",
                self.slept / 60_000
            ));
        }
        Waited {
            end,
            text: format!("{}\n{}", clean(&first), clean(&format!("Next: {next}"))),
        }
    }
    fn done(&self, end: WaitEnd) -> Waited {
        let first = format!("{}: {}", self.head(), self.status());
        self.waited(end, first, "nothing; this item is finished")
    }
    fn ready(&self, number: Option<u64>) -> Waited {
        let r = self.request;
        let file = self.file();
        let timeout = format!("--timeout={}", r.minutes);
        let mut again = vec!["wait"];
        if r.typed_file {
            again.push(file.as_str());
        }
        again.extend([r.project, r.item, "--after-merge"]);
        if r.minutes != 60 {
            again.push(timeout.as_str());
        }
        let branches = self.seen.item.map_or(&[][..], ItemStatus::branches);
        let (what, how) = match (number, branches) {
            (Some(n), _) => (
                format!("PR #{n}"),
                PendingCommand::new(&["shipcraft", "merge", &n.to_string()]).text(),
            ),
            (None, [branch]) => (
                format!("the PR of branch {branch}"),
                format!(
                    "{} gives its number",
                    PendingCommand::new(&["gh", "pr", "view", branch]).text()
                ),
            ),
            _ => ("its PR".into(), "shipcraft merge with its number".into()),
        };
        let folder = self
            .seen
            .project
            .map(|p| p.path().display().to_string())
            .unwrap_or_default();
        let next = format!(
            "check it and merge it (in {}: {how}), then run {}",
            pending_shell_quote(&folder),
            self.command(&again)
        );
        let first = format!("{}: ready to merge: {what}", self.head());
        self.waited(WaitEnd::ReadyToMerge, first, &next)
    }
    fn needs(&self, what: &str) -> Waited {
        let file = self.file();
        let pending = self.with_file("pending");
        let named = self.seen.entry.is_none_or(StatusEntry::listed);
        let next = if named {
            format!("{pending} shows the evidence and what to do")
        } else {
            format!(
                "read the output of its shipmaster run, or add \"{}\" to now in {file} and run {pending}",
                self.head()
            )
        };
        let first = format!("{}: needs a person: {what}", self.head());
        self.waited(WaitEnd::NeedsPerson, first, &next)
    }
    /// Exit 12; `grace` for row 9, `queue` when a queue runs.
    fn stopped(&self, queue: bool, other: bool) -> Waited {
        let file = self.file();
        let start = self.command(&["start", &file]);
        let queue_log = self.path(format!("{}/queue.log", self.folder()));
        let log = self.log();
        let reason = self.seen.entry.and_then(StatusEntry::reason);
        let cause = match (queue, other) {
            (false, _) => format!("no queue runs on {file}"),
            (true, false) => "the queue has not started it in 120 s".into(),
            (true, true) => "the queue does not start it while this holds".into(),
        };
        let next = if other {
            if matches!(reason, Some("not_in_now" | "not_listed")) {
                format!("put \"{}\" in now in {file}, then run {start}", self.head())
            } else {
                format!(
                    "fix what the line above says, then run {start}, which says so when a queue already runs"
                )
            }
        } else if queue {
            format!(
                "read {queue_log} and {log}, if they exist, for why it did not start; if they give no reason, the queue may still be fetching, so run the same command again; if they do, fix that and run {start} when this queue has ended, since a queue starts an item only once"
            )
        } else if reason.is_none() {
            format!(
                "read {queue_log} and {log}, if they exist, for why it did not start, and fix that; then run {start}"
            )
        } else {
            format!(
                "{} shows what is in progress; if that can start, run {start} ({queue_log} says why when it does not); if not, finish or clear it first",
                self.with_file("status")
            )
        };
        let first = format!("{}: stopped: {}; {cause}", self.head(), self.status());
        self.waited(WaitEnd::Stopped, first, &next)
    }
    fn twice(&self, kind: Twice, queue: bool) -> Result<Waited, Refusal> {
        Ok(match kind {
            Twice::Person | Twice::StaleOrUnread => self.needs(self.status()),
            Twice::Unread => {
                let problem = self.seen.project.and_then(ProjectView::problem);
                self.needs(&format!(
                    "project {} cannot be read: {}",
                    self.request.project,
                    problem.unwrap_or_default()
                ))
            }
            Twice::NoQueue => self.stopped(false, false),
            Twice::OtherWait => self.stopped(queue, true),
            Twice::Unknown => return Err(self.unknown()),
        })
    }
    fn unknown(&self) -> Refusal {
        let file = self.file();
        Refusal::new(
            "shipmaster",
            &format!(
                "nothing is known of item {} of project {}",
                self.request.item, self.request.project
            ),
            &format!(
                "{file} does not name it, the project's journal has no row of it, and no run holds its lock"
            ),
            &format!(
                "check the id, or put \"{}\" in now in {file} and run {}",
                self.head(),
                self.command(&["start", &file])
            ),
        )
    }
    /// Exit 20; `unconfirmed`: row 11 or 12 matched once, `running`: row 2 or 3 matched.
    fn still(&self, unconfirmed: Option<Twice>, running: bool) -> Waited {
        let status = match self.seen.entry {
            Some(entry) => entry.text().to_owned(),
            None if running => "running".into(),
            None if matches!(unconfirmed, Some(Twice::Unread | Twice::Unknown)) => {
                "without an entry in shipmaster status".into()
            }
            None => String::new(),
        };
        let mut first = format!("{}: still {status}", self.head());
        let step = self.seen.item.and_then(ItemStatus::step);
        if let Some(step) = step {
            first.push_str(&format!(", step {}", step.name()));
        }
        first.push_str(&format!(", after {} min", self.request.minutes));
        let held = self.seen.lock_held();
        if held && step.is_none() {
            first.push_str(&format!(
                "; its run has recorded no step, and without one shipmaster cannot see when it waits for your merge: read {}, or its own output when no queue started it",
                self.log()
            ));
        } else if !held && self.seen.item.and_then(ItemStatus::run_lock).is_some() {
            first.push_str(
                "; its run has no --queue, so shipmaster cannot see when it waits for your merge",
            );
        }
        self.waited(WaitEnd::StillGoing, first, "run the same command again")
    }
}
