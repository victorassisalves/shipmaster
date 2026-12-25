//! Core of the orchestrator: the item state machine, the scheduler and the ports.
//!
//! This crate knows nothing about git hosting, agents or user interfaces
//! (ADR-004). Adapters implement its ports; entry points translate to its
//! commands. `architecture/blueprint.toml` lists what it may depend on.
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

mod on_main;
pub use on_main::{BaseHistory, file_at_base};
mod ready_mark;
pub use ready_mark::*;

pub mod mask;
pub mod wait;
pub use wait::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Behavior,
    Mechanical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Queued,
    Spec,
    Red,
    Green,
    Pr,
    Ci,
    Review,
    Merge,
    Done,
    Fix,
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    Started,
    SpecReady,
    RedCommitted,
    GreenCommitted,
    PrOpened,
    CiPassed,
    ReviewApproved,
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Moved { from: State, to: State },
    Ignored { state: State },
}

pub struct Item {
    lane: Lane,
    state: State,
    tracking: Option<Tracking>,
}

/// What a tracked item knows beyond its state: its caps, its PR head and its counts.
struct Tracking {
    caps: Caps,
    head: Option<Sha>,
    rounds: Rounds,
}

impl Item {
    pub fn new(lane: Lane) -> Item {
        Item {
            lane,
            state: State::Queued,
            tracking: None,
        }
    }

    pub fn lane(&self) -> Lane {
        self.lane
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn apply(&mut self, fact: Fact) -> Outcome {
        let from = self.state;
        // A tracked item never moves on a result with no SHA.
        if self.tracking.is_some()
            && matches!(fact, Fact::PrOpened | Fact::CiPassed | Fact::ReviewApproved)
        {
            return Outcome::Ignored { state: from };
        }
        let to = match (self.lane, from, fact) {
            (Lane::Behavior, State::Queued, Fact::Started) => State::Spec,
            (Lane::Mechanical, State::Queued, Fact::Started) => State::Green,
            (Lane::Behavior, State::Spec, Fact::SpecReady) => State::Red,
            (Lane::Behavior, State::Red, Fact::RedCommitted) => State::Green,
            (_, State::Green, Fact::GreenCommitted) => State::Pr,
            (_, State::Pr, Fact::PrOpened) => State::Ci,
            (_, State::Ci, Fact::CiPassed) => State::Review,
            (_, State::Review, Fact::ReviewApproved) => State::Merge,
            (_, State::Merge, Fact::Merged) => State::Done,
            _ => return Outcome::Ignored { state: from },
        };
        self.state = to;
        Outcome::Moved { from, to }
    }
}

/// A git commit id: 40 or 64 hex digits. Equality ignores letter case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sha {
    // Lowercase ASCII hex digits; the tail past `len` stays zero.
    digits: [u8; 64],
    len: u8,
}

impl Sha {
    /// Returns `None` unless `hex` is exactly 40 or 64 ASCII hex digits.
    pub fn parse(hex: &str) -> Option<Sha> {
        let bytes = hex.as_bytes();
        let len: u8 = match bytes.len() {
            40 => 40,
            64 => 64,
            _ => return None,
        };
        if !bytes.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let mut digits = [0u8; 64];
        for (digit, byte) in digits.iter_mut().zip(bytes) {
            *digit = byte.to_ascii_lowercase();
        }
        Some(Sha { digits, len })
    }

    /// Forty `0` digits, as `Sha::parse` reads them; infallible (item 075).
    fn forty_zeros() -> Sha {
        let mut digits = [0u8; 64];
        for digit in digits.iter_mut().take(40) {
            *digit = b'0';
        }
        Sha { digits, len: 40 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub ci: u8,
    pub review: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rounds {
    pub ci_failures: u8,
    pub review: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Head(Sha),
    Ci { sha: Sha, passed: bool },
    Review { sha: Sha, approved: bool },
}

impl Item {
    pub fn tracked(lane: Lane, caps: Caps) -> Item {
        Item {
            lane,
            state: State::Queued,
            tracking: Some(Tracking {
                caps,
                head: None,
                rounds: Rounds {
                    ci_failures: 0,
                    review: 0,
                },
            }),
        }
    }

    pub fn report(&mut self, report: Report) -> Outcome {
        let from = self.state;
        let ignored = Outcome::Ignored { state: from };
        let Some(tracking) = self.tracking.as_mut() else {
            return ignored;
        };
        let to = match (from, report) {
            (
                State::Pr | State::Fix | State::Ci | State::Review | State::Merge,
                Report::Head(sha),
            ) if tracking.head != Some(sha) => {
                tracking.head = Some(sha);
                State::Ci
            }
            (State::Ci, Report::Ci { sha, passed }) if tracking.head == Some(sha) => {
                if passed {
                    tracking.rounds.ci_failures = 0;
                    State::Review
                } else {
                    let count = tracking.rounds.ci_failures.saturating_add(1);
                    tracking.rounds.ci_failures = count;
                    after_failure(count, tracking.caps.ci)
                }
            }
            (State::Review, Report::Review { sha, approved }) if tracking.head == Some(sha) => {
                if approved {
                    State::Merge
                } else {
                    let count = tracking.rounds.review.saturating_add(1);
                    tracking.rounds.review = count;
                    after_failure(count, tracking.caps.review)
                }
            }
            _ => return ignored,
        };
        self.state = to;
        Outcome::Moved { from, to }
    }

    /// Item 150: back in state pr with no head and no counts, for the replay after a noted
    /// round.
    pub(crate) fn restart_pr(&mut self) {
        if let Some(tracking) = self.tracking.as_mut() {
            tracking.head = None;
            tracking.rounds = Rounds {
                ci_failures: 0,
                review: 0,
            };
            self.state = State::Pr;
        }
    }

    pub fn head(&self) -> Option<Sha> {
        self.tracking.as_ref().and_then(|tracking| tracking.head)
    }

    pub fn rounds(&self) -> Rounds {
        self.tracking.as_ref().map_or(
            Rounds {
                ci_failures: 0,
                review: 0,
            },
            |tracking| tracking.rounds,
        )
    }
}

/// The round caps of every entry point but `run_with_fixes`, which takes its run's caps
/// (item 020).
const CAPS: Caps = DEFAULT_CAPS;

/// Where a failure sends the item: to a person once the count reached the cap.
fn after_failure(count: u8, cap: u8) -> State {
    if count >= cap {
        State::Waiting
    } else {
        State::Fix
    }
}

// Item 003: `orq run --dry-run`, its types, its two ports and its checks.
use std::fmt;

/// Who does a phase, as `.shipcraft.toml` [roles] names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}
impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.agent)?;
        match (&self.model, &self.effort) {
            (Some(model), Some(effort)) => write!(f, " ({model}, effort {effort})"),
            (Some(model), None) => write!(f, " ({model})"),
            (None, Some(effort)) => write!(f, " (effort {effort})"),
            (None, None) => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roles {
    pub red: Option<Role>,
    pub green: Option<Role>,
    pub review: Option<Role>,
}

/// What orq reads of `shipcraft status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectStatus {
    branch: String,
    open_locks: Vec<String>,
}
impl ProjectStatus {
    pub fn new(branch: &str, open_locks: &[&str]) -> ProjectStatus {
        Self {
            branch: branch.into(),
            open_locks: open_locks.iter().map(|s| (*s).into()).collect(),
        }
    }
    pub fn branch(&self) -> &str {
        &self.branch
    }
    /// As status prints them, in its order.
    pub fn open_locks(&self) -> &[String] {
        &self.open_locks
    }
}

/// Item 082: the codes a `Refusal` carries, one per kind; snake_case ASCII, never renamed,
/// and a case that prints one keeps it.
pub mod refusal_code {
    pub const REFUSED: &str = "refused";
    pub const ARGUMENT_NOT_UTF8: &str = "argument_not_utf8";
    pub const QUEUE_FILE_MISSING: &str = "queue_file_missing";
    pub const QUEUE_FILE_UNREADABLE: &str = "queue_file_unreadable";
    pub const QUEUE_FILE_INVALID: &str = "queue_file_invalid";
    pub const QUEUE_FILE_INSIDE_PROJECT: &str = "queue_file_inside_project";
    pub const GIT_MISSING: &str = "git_missing";
    pub const GIT_FAILED: &str = "git_failed";
    pub const JOURNAL_UNREADABLE: &str = "journal_unreadable";
    pub const JOURNAL_MISSING: &str = "journal_missing";
    pub const REPORT_ITEM_UNKNOWN: &str = "report_item_unknown";
    pub const ANSWER_IN_AGENT_SESSION: &str = "answer_in_agent_session";
    pub const ANSWERS_UNUSABLE: &str = "answers_unusable";
    pub const ANSWER_ID_UNKNOWN: &str = "answer_id_unknown";
    pub const ANSWER_CHOICE_NOT_TAKEN: &str = "answer_choice_not_taken";
    pub const ANSWER_NOTE_INVALID: &str = "answer_note_invalid";
    pub const ANSWER_NOTE_NOT_TAKEN: &str = "answer_note_not_taken";
    pub const ANSWER_CHECKOUT_DIRTY: &str = "answer_checkout_dirty";
    pub const ANSWER_NOTE_MISSING: &str = "answer_note_missing";
    pub const COMMAND_DEADLINE: &str = "command_deadline";
    /// Item 117: `orq watch` names a project its queue file does not name.
    pub const WATCH_PROJECT_UNKNOWN: &str = "watch_project_unknown";
    /// Item 117: an item's events folder is a link, not a folder, or cannot be listed.
    pub const EVENTS_UNREADABLE: &str = "events_unreadable";
    /// Item 103: `item check`'s project is not a folder.
    pub const PROJECT_NOT_FOUND: &str = "project_not_found";
    /// Item 103: no item file for the id.
    pub const ITEM_FILE_MISSING: &str = "item_file_missing";
    /// Item 103: more than one item file for the id.
    pub const ITEM_FILE_AMBIGUOUS: &str = "item_file_ambiguous";
    /// Item 105: a session may not write a card for a person.
    pub const ITEM_IN_AGENT_SESSION: &str = "item_in_agent_session";
    /// Item 105: an entry already takes the requested item id.
    pub const ITEM_ID_TAKEN: &str = "item_id_taken";
    /// Item 105: the new item file could not be written.
    pub const ITEM_WRITE_FAILED: &str = "item_write_failed";
    /// Item 153: `SHIPMASTER_HOME` is not an absolute path, or the installation queue's place
    /// is a link or not of its kind.
    pub const INSTALLATION_HOME_INVALID: &str = "installation_home_invalid";
    /// Item 154: the kinds of `shipmaster item ready` (item 106).
    pub const QUEUE_FILE_NOT_LISTED: &str = "queue_file_not_listed";
    pub const QUEUE_PROJECT_UNKNOWN: &str = "queue_project_unknown";
    pub const ITEM_NOT_READY: &str = "item_not_ready";
    pub const QUEUE_FILE_CHANGED: &str = "queue_file_changed";
    pub const QUEUE_WRITE_FAILED: &str = "queue_write_failed";
    pub const INSTALLATION_QUEUE_MISSING: &str = "installation_queue_missing";
    pub const PROJECT_IN_OTHER_QUEUE: &str = "project_in_other_queue";
    /// Item 164: the queue file was imported into the installation queue, or is being.
    pub const QUEUE_FILE_IMPORTED: &str = "queue_file_imported";
    /// The usage document's code (choice 7); no `Refusal` carries it.
    pub const USAGE: &str = "usage";
}
/// Item 093: the closed set of refusal codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefusalCode {
    Refused,
    ArgumentNotUtf8,
    QueueFileMissing,
    QueueFileUnreadable,
    QueueFileInvalid,
    QueueFileInsideProject,
    GitMissing,
    GitFailed,
    JournalUnreadable,
    JournalMissing,
    ReportItemUnknown,
    AnswerInAgentSession,
    AnswersUnusable,
    AnswerIdUnknown,
    AnswerChoiceNotTaken,
    AnswerNoteInvalid,
    AnswerNoteNotTaken,
    AnswerCheckoutDirty,
    AnswerNoteMissing,
    CommandDeadline,
    WatchProjectUnknown,
    EventsUnreadable,
    ProjectNotFound,
    ItemFileMissing,
    ItemFileAmbiguous,
    ItemInAgentSession,
    ItemIdTaken,
    ItemWriteFailed,
    InstallationHomeInvalid,
    QueueFileNotListed,
    QueueProjectUnknown,
    ItemNotReady,
    QueueFileChanged,
    QueueWriteFailed,
    InstallationQueueMissing,
    /// Item 163.
    ProjectInOtherQueue,
    /// Item 164.
    QueueFileImported,
}
impl RefusalCode {
    /// Every code, in the order of `refusal_code`'s constants.
    pub const ALL: &'static [RefusalCode] = &[
        Self::Refused,
        Self::ArgumentNotUtf8,
        Self::QueueFileMissing,
        Self::QueueFileUnreadable,
        Self::QueueFileInvalid,
        Self::QueueFileInsideProject,
        Self::GitMissing,
        Self::GitFailed,
        Self::JournalUnreadable,
        Self::JournalMissing,
        Self::ReportItemUnknown,
        Self::AnswerInAgentSession,
        Self::AnswersUnusable,
        Self::AnswerIdUnknown,
        Self::AnswerChoiceNotTaken,
        Self::AnswerNoteInvalid,
        Self::AnswerNoteNotTaken,
        Self::AnswerCheckoutDirty,
        Self::AnswerNoteMissing,
        Self::CommandDeadline,
        Self::WatchProjectUnknown,
        Self::EventsUnreadable,
        Self::ProjectNotFound,
        Self::ItemFileMissing,
        Self::ItemFileAmbiguous,
        Self::ItemInAgentSession,
        Self::ItemIdTaken,
        Self::ItemWriteFailed,
        Self::InstallationHomeInvalid,
        Self::QueueFileNotListed,
        Self::QueueProjectUnknown,
        Self::ItemNotReady,
        Self::QueueFileChanged,
        Self::QueueWriteFailed,
        Self::InstallationQueueMissing,
        Self::ProjectInOtherQueue,
        Self::QueueFileImported,
    ];
    /// The code's name: the `refusal_code` constant of the same name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refused => refusal_code::REFUSED,
            Self::ArgumentNotUtf8 => refusal_code::ARGUMENT_NOT_UTF8,
            Self::QueueFileMissing => refusal_code::QUEUE_FILE_MISSING,
            Self::QueueFileUnreadable => refusal_code::QUEUE_FILE_UNREADABLE,
            Self::QueueFileInvalid => refusal_code::QUEUE_FILE_INVALID,
            Self::QueueFileInsideProject => refusal_code::QUEUE_FILE_INSIDE_PROJECT,
            Self::GitMissing => refusal_code::GIT_MISSING,
            Self::GitFailed => refusal_code::GIT_FAILED,
            Self::JournalUnreadable => refusal_code::JOURNAL_UNREADABLE,
            Self::JournalMissing => refusal_code::JOURNAL_MISSING,
            Self::ReportItemUnknown => refusal_code::REPORT_ITEM_UNKNOWN,
            Self::AnswerInAgentSession => refusal_code::ANSWER_IN_AGENT_SESSION,
            Self::AnswersUnusable => refusal_code::ANSWERS_UNUSABLE,
            Self::AnswerIdUnknown => refusal_code::ANSWER_ID_UNKNOWN,
            Self::AnswerChoiceNotTaken => refusal_code::ANSWER_CHOICE_NOT_TAKEN,
            Self::AnswerNoteInvalid => refusal_code::ANSWER_NOTE_INVALID,
            Self::AnswerNoteNotTaken => refusal_code::ANSWER_NOTE_NOT_TAKEN,
            Self::AnswerCheckoutDirty => refusal_code::ANSWER_CHECKOUT_DIRTY,
            Self::AnswerNoteMissing => refusal_code::ANSWER_NOTE_MISSING,
            Self::CommandDeadline => refusal_code::COMMAND_DEADLINE,
            Self::WatchProjectUnknown => refusal_code::WATCH_PROJECT_UNKNOWN,
            Self::EventsUnreadable => refusal_code::EVENTS_UNREADABLE,
            Self::ProjectNotFound => refusal_code::PROJECT_NOT_FOUND,
            Self::ItemFileMissing => refusal_code::ITEM_FILE_MISSING,
            Self::ItemFileAmbiguous => refusal_code::ITEM_FILE_AMBIGUOUS,
            Self::ItemInAgentSession => refusal_code::ITEM_IN_AGENT_SESSION,
            Self::ItemIdTaken => refusal_code::ITEM_ID_TAKEN,
            Self::ItemWriteFailed => refusal_code::ITEM_WRITE_FAILED,
            Self::InstallationHomeInvalid => refusal_code::INSTALLATION_HOME_INVALID,
            Self::QueueFileNotListed => refusal_code::QUEUE_FILE_NOT_LISTED,
            Self::QueueProjectUnknown => refusal_code::QUEUE_PROJECT_UNKNOWN,
            Self::ItemNotReady => refusal_code::ITEM_NOT_READY,
            Self::QueueFileChanged => refusal_code::QUEUE_FILE_CHANGED,
            Self::QueueWriteFailed => refusal_code::QUEUE_WRITE_FAILED,
            Self::InstallationQueueMissing => refusal_code::INSTALLATION_QUEUE_MISSING,
            Self::ProjectInOtherQueue => refusal_code::PROJECT_IN_OTHER_QUEUE,
            Self::QueueFileImported => refusal_code::QUEUE_FILE_IMPORTED,
        }
    }
    /// The code named exactly `name`; `None` for any other text, `usage` included.
    pub fn from_name(name: &str) -> Option<RefusalCode> {
        Self::ALL.iter().copied().find(|kind| kind.as_str() == name)
    }
}
impl std::fmt::Display for RefusalCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Item 082: the keys of a refusal's `args`; a key's meaning never changes.
pub mod refusal_arg {
    pub const PATH: &str = "path";
    /// Item 117: a project's name in the queue file.
    pub const PROJECT: &str = "project";
    pub const ARGUMENT: &str = "argument";
    pub const FILE: &str = "file";
    pub const JOURNAL: &str = "journal";
    pub const ID: &str = "id";
    pub const CHOICE: &str = "choice";
    pub const ACTION: &str = "action";
    pub const ITEM: &str = "item";
    pub const FILES: &str = "files";
    /// Item 154: the codes of the blocks that keep an item from being ready.
    pub const BLOCKED_BY: &str = "blocked_by";
    /// Item 164: the installation's queue file an imported queue file moved to.
    pub const IMPORTED_TO: &str = "imported_to";
}
pub const ERROR_SCHEMA: &str = "shipmaster-error";
pub const ERROR_VERSION: u32 = 1;
pub const ITEM_CHECK_SCHEMA: &str = "shipmaster-item-check";
pub const ITEM_CHECK_VERSION: u32 = 1;

/// A refusal: `<by> refused: <what>`, then `Why: …`, then `Next: …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    by: String,
    what: String,
    text: String,
    /// Item 082: boxed, so a `Result` that carries a refusal stays small.
    meta: Box<RefusalMeta>,
}
/// Item 082: a refusal's code and the values it cites; item 093: its kind, `why` and `next`,
/// filled once when the refusal is built.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RefusalMeta {
    kind: RefusalCode,
    why: String,
    next: String,
    args: Vec<(&'static str, String)>,
}
impl RefusalMeta {
    fn new(why: String, next: String) -> Box<RefusalMeta> {
        Box::new(RefusalMeta {
            kind: RefusalCode::Refused,
            why,
            next,
            args: Vec::new(),
        })
    }
    /// The rest of the first line after the first that starts with "Why: ", then of the first
    /// after it that starts with "Next: "; empty when absent (item 082's rule).
    fn read(text: &str) -> Box<RefusalMeta> {
        let mut lines = text.lines().skip(1);
        let why = lines.by_ref().find_map(|line| line.strip_prefix("Why: "));
        let next = why.and_then(|_| lines.find_map(|line| line.strip_prefix("Next: ")));
        Self::new(why.unwrap_or("").into(), next.unwrap_or("").into())
    }
}
impl Refusal {
    /// Item 093: the refusal's code, `RefusalCode::Refused` unless a site gave one.
    pub fn kind(&self) -> RefusalCode {
        self.meta.kind
    }
    /// Item 093: the refusal with `kind` as its code; nothing else changes.
    pub fn with_kind(mut self, kind: RefusalCode) -> Refusal {
        self.meta.kind = kind;
        self
    }
    /// Item 082: the refusal with the kind named `code`; a name `RefusalCode::from_name` does
    /// not know leaves the kind as it was (item 093). Kept for item 082's locked cases;
    /// product code calls `with_kind`.
    pub fn with_code(self, code: &'static str) -> Refusal {
        match RefusalCode::from_name(code) {
            Some(kind) => self.with_kind(kind),
            None => self,
        }
    }
    /// Item 082: the refusal's code, `refusal_code::REFUSED` unless a site gave one.
    pub fn code(&self) -> &str {
        self.kind().as_str()
    }
    /// Item 082: the refusal with `key` cited as `value` folded to one line; a later call
    /// with the same key replaces the value. The text does not change.
    pub fn with_arg(mut self, key: &'static str, value: &str) -> Refusal {
        let value = one_line(value);
        match self.meta.args.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v = value,
            None => self.meta.args.push((key, value)),
        }
        self
    }
    /// Item 082: the values the refusal cites, in the order first added.
    pub fn args(&self) -> &[(&'static str, String)] {
        &self.meta.args
    }
    /// Item 082: the rest of the first line that starts with "Why: ".
    pub fn why(&self) -> &str {
        &self.meta.why
    }
    /// Item 082: the rest of the first line after the Why line that starts with "Next: ".
    pub fn next(&self) -> &str {
        &self.meta.next
    }
    /// orq's own: "<by> refused: <what>\nWhy: <why>\nNext: <next>".
    /// Each line break inside `what`, `why` or `next` becomes a single space (each line
    /// trimmed, blank lines dropped), so the text is always exactly three lines.
    pub fn new(by: &str, what: &str, why: &str, next: &str) -> Refusal {
        let (what, why, next) = (one_line(what), one_line(why), one_line(next));
        Self {
            by: by.into(),
            text: format!("{by} refused: {what}\nWhy: {why}\nNext: {next}"),
            what,
            meta: RefusalMeta::new(why, next),
        }
    }
    /// A tool's refusal kept as text. `None` unless the first line is "<by> refused: <what>",
    /// a later line starts with "Why: " and a line after that starts with "Next: ".
    /// Trailing newlines are dropped; nothing else changes.
    pub fn verbatim(text: &str) -> Option<Refusal> {
        let text = text.trim_end_matches(['\n', '\r']);
        let mut lines = text.lines();
        let (by, what) = lines.next()?.split_once(" refused: ")?;
        if by.is_empty() || by.contains(char::is_whitespace) {
            return None;
        }
        lines.by_ref().find(|line| line.starts_with("Why: "))?;
        lines.find(|line| line.starts_with("Next: "))?;
        Some(Self {
            by: by.into(),
            what: what.into(),
            text: text.into(),
            meta: RefusalMeta::read(text),
        })
    }
    pub fn by(&self) -> &str {
        &self.by
    }
    pub fn what(&self) -> &str {
        &self.what
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}
/// The lines of `text`, each trimmed, blank ones dropped, joined by single spaces.
fn one_line(text: &str) -> String {
    text.split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToolError {
    Missing {
        program: String,
    },
    Refused(Refusal),
    Failed {
        what: String,
        detail: String,
    },
    /// Item 078: the command ran past its deadline and orq stopped it.
    TimedOut {
        what: String,
        detail: String,
    },
    /// Item 096: the run was cancelled before this call ran, or while it ran; read as
    /// `Failed`.
    Cancelled {
        what: String,
        detail: String,
    },
}

/// Item 048: what `shipcraft check` printed about the open lock.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LockCheck {
    /// `shipcraft: all locked cases pass; lock <lock> closes in this commit.`: Shipcraft
    /// staged `<lock>` closed.
    Closes { lock: String },
    /// `shipcraft: locked cases still fail; lock <lock> stays open.`
    StaysOpen { lock: String },
    /// `shipcraft: no open lock; commit allowed.`
    NoOpenLock,
    /// Item 139: as `StaysOpen`, with the end of what the check printed, already masked: 1 to
    /// 168 lines, at most 41 and a label for each of at most 4 suites.
    StillFails { lock: String, output: Vec<String> },
}

/// Port: `shipcraft check` with no argument (item 048): the subcommand, not
/// `.shipcraft.toml`'s `check` command. Never gains a required method.
pub trait ShipcraftCheck {
    /// Runs `shipcraft check` in the project and reads its verdict line.
    fn check(&self) -> Result<LockCheck, ToolError>;
}

/// Port: what orq reads from Shipcraft. Never gains a required method.
pub trait ShipcraftRead {
    /// `Ok(None)` when the project has no `.shipcraft.toml`. Never runs the program.
    fn roles(&self) -> Result<Option<Roles>, ToolError>;
    /// Runs `shipcraft status` in the project.
    fn status(&self) -> Result<ProjectStatus, ToolError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSpec {
    id: String,
    title: String,
    lane: Lane,
    interface: Option<String>,
    path: Option<String>,
    areas: Areas,
    shipped_fix: Option<ShippedFix>,
    card: DiscoveryCard,
    ready_facts: ReadyFacts,
}
impl ItemSpec {
    pub fn new(id: &str, title: &str, lane: Lane, interface: Option<&str>) -> ItemSpec {
        Self {
            id: id.into(),
            title: title.into(),
            lane,
            interface: interface.map(|text| text.trim().to_owned()),
            path: None,
            areas: Areas::whole(),
            shipped_fix: None,
            card: DiscoveryCard::new(false, false, false, 0),
            ready_facts: ReadyFacts::default(),
        }
    }
    /// Replaces the card. `ItemSpec::new` sets `DiscoveryCard::new(false, false, false, 0)`.
    pub fn with_card(mut self, card: DiscoveryCard) -> ItemSpec {
        self.card = card;
        self
    }
    /// The item file's discovery card (item 052).
    pub fn card(&self) -> &DiscoveryCard {
        &self.card
    }
    pub fn with_shipped_fix(mut self, fix: ShippedFix) -> ItemSpec {
        self.shipped_fix = Some(fix);
        self
    }
    pub fn shipped_fix(&self) -> Option<&ShippedFix> {
        self.shipped_fix.as_ref()
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn lane(&self) -> Lane {
        self.lane
    }
    /// The section's text, heading excluded, trimmed.
    pub fn interface(&self) -> Option<&str> {
        self.interface.as_deref()
    }
    /// The areas the item file's `Area:` line declares. Replaces the current ones.
    pub fn with_areas(mut self, areas: Areas) -> ItemSpec {
        self.areas = areas;
        self
    }
    /// The declared areas. `Areas::whole()` unless `with_areas` set others.
    pub fn areas(&self) -> &Areas {
        &self.areas
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ItemError {
    NotFound { item: String },
    Ambiguous { item: String, paths: Vec<String> },
    Unreadable { path: String, detail: String },
}

/// Port: where items come from (ADR-010). Never gains a required method.
pub trait ItemSource {
    fn load(&self, item: &str) -> Result<ItemSpec, ItemError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    project: String,
    /// Item 141: the item as the person named it, an id or a path.
    arg: String,
    item: ItemSpec,
    status: ProjectStatus,
    red: Option<Role>,
    green: Role,
    review: Option<Role>,
}
impl Plan {
    pub fn item(&self) -> &ItemSpec {
        &self.item
    }
    pub fn status(&self) -> &ProjectStatus {
        &self.status
    }
    /// `None` on the mechanical lane, even when set.
    pub fn red(&self) -> Option<&Role> {
        self.red.as_ref()
    }
    pub fn green(&self) -> &Role {
        &self.green
    }
    pub fn review(&self) -> Option<&Role> {
        self.review.as_ref()
    }
}
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let locks = if self.status.open_locks.is_empty() {
            "none".to_owned()
        } else {
            self.status.open_locks.join(", ")
        };
        let lane = match self.item.lane {
            Lane::Behavior => "behavior",
            Lane::Mechanical => "mechanical",
        };
        writeln!(f, "shipmaster: item {}: {}", self.item.id, self.item.title)?;
        writeln!(
            f,
            "shipmaster: project {}, branch {}, open locks: {locks}",
            self.project, self.status.branch
        )?;
        writeln!(f, "shipmaster: lane {lane}")?;
        if let (Lane::Behavior, Some(fix)) = (self.item.lane, self.item.shipped_fix()) {
            writeln!(f, "shipmaster: fixes a shipped release: {fix}")?;
        }
        match &self.red {
            Some(red) => writeln!(f, "shipmaster: red: {red}")?,
            None => writeln!(f, "shipmaster: red: skipped (mechanical lane)")?,
        }
        writeln!(f, "shipmaster: green: {}", self.green)?;
        match &self.review {
            Some(review) => writeln!(f, "shipmaster: review: {review}")?,
            None => writeln!(
                f,
                "shipmaster: review: not set in .shipcraft.toml (Shipcraft's default applies)"
            )?,
        }
        write!(f, "shipmaster: dry run: no session started")
    }
}

fn tool_refusal(error: ToolError) -> Refusal {
    let timed_out = error.timed_out();
    let refusal = match error {
        ToolError::Refused(refusal) => refusal,
        ToolError::Missing { program } => Refusal::new(
            "shipmaster",
            &format!("{program} is not installed or not on PATH"),
            "shipmaster reads the project's state through Shipcraft and could not start it",
            "install Shipcraft or put it on PATH, then run again",
        ),
        ToolError::Failed { what, detail }
        | ToolError::TimedOut { what, detail }
        | ToolError::Cancelled { what, detail } => Refusal::new(
            "shipmaster",
            &format!("{what} failed"),
            &detail,
            &format!("fix {what} and run again"),
        ),
    };
    deadline_coded(timed_out, refusal)
}

impl ToolError {
    /// Item 078: whether the command ran past its deadline.
    pub(crate) fn timed_out(&self) -> bool {
        matches!(self, ToolError::TimedOut { .. })
    }
}

/// Item 078: a refusal built from a `TimedOut` is the one built from the `Failed` with the
/// same fields, coded `command_deadline` in place of any other code.
pub(crate) fn deadline_coded(timed_out: bool, refusal: Refusal) -> Refusal {
    if timed_out {
        refusal.with_kind(RefusalCode::CommandDeadline)
    } else {
        refusal
    }
}

fn item_refusal(error: ItemError) -> Refusal {
    match error {
        ItemError::NotFound { item } => Refusal::new(
            "shipmaster",
            &format!("item {item} not found"),
            "no file in docs/items matches it",
            "give the item's id as in docs/items/item-<id>-*.md, or the path to its file",
        ),
        ItemError::Ambiguous { item, paths } => Refusal::new(
            "shipmaster",
            &format!(
                "item {item} matches more than one file: {}",
                paths.join(", ")
            ),
            "an id must name one file",
            "give the path to the item's file instead",
        ),
        ItemError::Unreadable { path, detail } => Refusal::new(
            "shipmaster",
            &format!("item file {path} cannot be read"),
            &detail,
            "fix the item file and run again",
        ),
    }
}

fn missing_role(phase: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        &format!("no {phase} role in .shipcraft.toml [roles]"),
        &format!("the item's lane needs a {phase} session, and nobody types a role"),
        &format!("set {phase} in .shipcraft.toml [roles], then run again"),
    )
}

/// Item 073: `orq run`'s refusal when `marker` is set, as `orq queue` and `orq answer` refuse.
pub fn run_session_refusal(marker: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        "shipmaster run does not run inside an agent session that shipmaster started",
        &format!(
            "{marker} or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session must not start an item's run"
        ),
        &format!(
            "run shipmaster run from your own shell, outside every agent session; if this shell is not one, run unset {marker} ORQ_SESSION, then run shipmaster run again"
        ),
    )
}

/// The checks of `orq run --dry-run`, in the order under Behavior.
pub fn dry_run(
    project: &str,
    item: &str,
    shipcraft: &dyn ShipcraftRead,
    items: &dyn ItemSource,
) -> Result<Plan, Refusal> {
    let roles = shipcraft.roles().map_err(tool_refusal)?.ok_or_else(|| {
        Refusal::new(
            "shipmaster",
            &format!("{project} does not use Shipcraft (no .shipcraft.toml)"),
            "shipmaster runs items only in projects that use Shipcraft",
            "run `shipcraft init` in the project, or name a project that uses Shipcraft",
        )
    })?;
    let status = shipcraft.status().map_err(tool_refusal)?;
    let spec = items.load(item).map_err(item_refusal)?;
    let red = match spec.lane {
        Lane::Behavior => Some(roles.red.ok_or_else(|| missing_role("red"))?),
        Lane::Mechanical => None,
    };
    let green = roles.green.ok_or_else(|| missing_role("green"))?;
    if spec.lane == Lane::Behavior && spec.interface().is_none_or(|text| text.trim().is_empty()) {
        return Err(Refusal::new(
            "shipmaster",
            &format!("item {} has no frozen interface", spec.id),
            "the behavior lane writes the frozen interface in every phase prompt",
            "add a `## Frozen interface` section to the item file",
        ));
    }
    Ok(Plan {
        project: project.into(),
        arg: item.into(),
        item: spec,
        status,
        red,
        green,
        review: roles.review,
    })
}

use std::path::{Path, PathBuf};
use std::time::Duration;

/// A phase a session does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Phase {
    Red,
    Green,
    Fix,
    /// Item 050: a journal-only phase; the draft session request keeps Green.
    Draft,
}
impl Phase {
    /// Red and green name their brief; fix uses green's.
    pub fn name(self) -> &'static str {
        match self {
            Phase::Red => "red",
            Phase::Green => "green",
            Phase::Fix => "fix",
            Phase::Draft => "draft",
        }
    }
}

/// The prompt of a phase session, in the order under Behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhasePrompt {
    phase: Phase,
    brief: String,
    id: String,
    title: String,
    item_path: String,
    interface: Option<String>,
    env_names: Vec<String>,
    /// Item 037: a GREEN prompt says how to report a wrong test.
    wrong_test: bool,
    /// Item 040: a RED prompt names the `shipcraft red --fix` command.
    shipped_fix: Option<ShippedFix>,
    /// Item 049: a draft GREEN's prompt.
    draft: bool,
}
impl PhasePrompt {
    /// `brief`: the text of `.shipcraft/briefs/<phase>.md`; `item_path`: the item file, as the caller shows it.
    /// never `Phase::Draft` (item 050: a journal-only phase)
    pub fn new(phase: Phase, brief: &str, item: &ItemSpec, item_path: &str) -> PhasePrompt {
        Self {
            phase,
            brief: brief.trim_end_matches(['\n', '\r']).to_owned(),
            id: item.id().to_owned(),
            title: item.title().to_owned(),
            item_path: item_path.to_owned(),
            interface: item
                .interface()
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            env_names: Vec::new(),
            wrong_test: false,
            shipped_fix: item.shipped_fix().cloned(),
            draft: false,
        }
    }
    /// Names only: each entry is cut at its first `=`; empty ones are dropped; sorted, each once.
    pub fn with_env_names(mut self, names: &[&str]) -> PhasePrompt {
        let mut names: Vec<String> = names
            .iter()
            .map(|entry| entry.split_once('=').map_or(*entry, |(name, _)| name))
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        names.sort();
        names.dedup();
        self.env_names = names;
        self
    }
}
impl fmt::Display for PhasePrompt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.phase.name();
        let brief_file = format!(".shipcraft/briefs/{name}.md");
        if self.draft {
            writeln!(f, "{DRAFT_FIRST_LINE}")?;
        } else {
            writeln!(
                f,
                "You are the {} session. Follow the phase brief below, for the item after it.",
                name.to_ascii_uppercase()
            )?;
        }
        writeln!(f)?;
        writeln!(f, "----- {brief_file} -----")?;
        writeln!(f, "{}", self.brief)?;
        writeln!(f, "----- end of {brief_file} -----")?;
        writeln!(f)?;
        writeln!(f, "Item {}: {}", self.id, self.title)?;
        writeln!(f, "Item file: {}", self.item_path)?;
        writeln!(f)?;
        match &self.interface {
            Some(interface) => {
                writeln!(
                    f,
                    "----- frozen interface (from the item file: the tests call it, and no phase changes it) -----"
                )?;
                writeln!(f, "{interface}")?;
                writeln!(f, "----- end of frozen interface -----")?;
            }
            None => writeln!(f, "No frozen interface in the item file.")?,
        }
        writeln!(f)?;
        if self.draft {
            for line in DRAFT_LINES {
                writeln!(f, "{line}")?;
            }
            writeln!(f)?;
        } else if self.wrong_test && self.phase == Phase::Green {
            for line in WRONG_TEST_LINES {
                writeln!(f, "{line}")?;
            }
            writeln!(f)?;
        }
        if let (Phase::Red, Some(fix)) = (self.phase, &self.shipped_fix) {
            writeln!(f, "{}", fix.red_line())?;
            writeln!(f)?;
        }
        let names = if self.env_names.is_empty() {
            "none".to_owned()
        } else {
            self.env_names.join(", ")
        };
        writeln!(f, "Environment variables (names only): {names}")?;
        write!(f, "Do this phase only, and start no other session.")
    }
}

/// The permission a session runs with. Each agent runner maps it to its agent's own flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PermissionMode {
    /// The agent's automatic mode, as item 004 measured it (ADR-009).
    #[default]
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRequest {
    role: Role,
    phase: Phase,
    dir: PathBuf,
    prompt: String,
    timeout: Duration,
    permission: PermissionMode,
    session_dir: Option<PathBuf>,
    /// Item 145: what follows the prompt on standard input.
    input: Option<String>,
}
impl SessionRequest {
    /// Permission mode `Auto`. The accessors return exactly what was given.
    /// never `Phase::Draft` (item 050: a journal-only phase)
    pub fn new(
        role: &Role,
        phase: Phase,
        dir: &Path,
        prompt: &str,
        timeout: Duration,
    ) -> SessionRequest {
        Self {
            role: role.clone(),
            phase,
            dir: dir.into(),
            prompt: prompt.into(),
            timeout,
            permission: PermissionMode::Auto,
            session_dir: None,
            input: None,
        }
    }
    /// The checkout's git dir, in which the runner records the session's process group while
    /// it runs (item 013 choice 8); the runner names the file. `new` leaves it `None`.
    pub fn with_session_dir(mut self, git_dir: &Path) -> SessionRequest {
        self.session_dir = Some(git_dir.to_owned());
        self
    }
    pub fn session_dir(&self) -> Option<&Path> {
        self.session_dir.as_deref()
    }
    pub fn with_permission(mut self, mode: PermissionMode) -> SessionRequest {
        self.permission = mode;
        self
    }
    pub fn role(&self) -> &Role {
        &self.role
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn prompt(&self) -> &str {
        &self.prompt
    }
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
    pub fn permission(&self) -> PermissionMode {
        self.permission
    }
}

/// Token counts as the agent reports them, with no conversion. `Default` is all zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    counts: [u64; 5],
}
impl Tokens {
    pub fn new(
        input: u64,
        cache_read: u64,
        cache_write: u64,
        output: u64,
        reasoning: u64,
    ) -> Tokens {
        Self {
            counts: [input, cache_read, cache_write, output, reasoning],
        }
    }
    pub fn input(&self) -> u64 {
        self.counts[0]
    }
    pub fn cache_read(&self) -> u64 {
        self.counts[1]
    }
    pub fn cache_write(&self) -> u64 {
        self.counts[2]
    }
    pub fn output(&self) -> u64 {
        self.counts[3]
    }
    pub fn reasoning(&self) -> u64 {
        self.counts[4]
    }
}

/// How a session ended. Not `Eq`: the cost is a float (never NaN, see `with_cost_usd`).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionEnd {
    exit_code: Option<i32>,
    timed_out: bool,
    final_message: Option<String>,
    error: Option<String>,
    tokens: Tokens,
    cost_usd: Option<f64>,
    session_id: Option<String>,
}
impl SessionEnd {
    /// No final message, no error, no session id, zero tokens, no cost.
    pub fn new(exit_code: Option<i32>, timed_out: bool) -> SessionEnd {
        Self {
            exit_code,
            timed_out,
            final_message: None,
            error: None,
            tokens: Tokens::default(),
            cost_usd: None,
            session_id: None,
        }
    }
    /// Trailing whitespace dropped; empty after that leaves `final_message()` `None`.
    pub fn with_final_message(mut self, text: &str) -> SessionEnd {
        let text = text.trim_end();
        self.final_message = (!text.is_empty()).then(|| text.to_owned());
        self
    }
    /// Trimmed; empty after that leaves `error()` `None`.
    pub fn with_error(mut self, text: &str) -> SessionEnd {
        let text = text.trim();
        self.error = (!text.is_empty()).then(|| text.to_owned());
        self
    }
    pub fn with_tokens(mut self, tokens: Tokens) -> SessionEnd {
        self.tokens = tokens;
        self
    }
    /// Kept only when finite and not negative; otherwise `cost_usd()` is `None`.
    pub fn with_cost_usd(mut self, usd: f64) -> SessionEnd {
        self.cost_usd = (usd.is_finite() && usd >= 0.0).then_some(usd);
        self
    }
    /// As given to `new`.
    pub fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }
    /// As given to `new`.
    pub fn timed_out(&self) -> bool {
        self.timed_out
    }
    pub fn final_message(&self) -> Option<&str> {
        self.final_message.as_deref()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn tokens(&self) -> Tokens {
        self.tokens
    }
    pub fn cost_usd(&self) -> Option<f64> {
        self.cost_usd
    }
}

/// Port: starts one headless agent session and waits for its end. Never gains a required method.
pub trait AgentRunner {
    /// `Err` only when no session ran: no process was started, or (items 044 and 046) the agent exited at once with empty stdout because it rejected a flag orq gives it or refused to start without a protection orq asks for; otherwise always `Ok`.
    /// In the `SessionEnd`,
    /// `exit_code()` is `None` when a signal ended the process (the timeout's kill among them),
    /// and `timed_out()` is true only when the runner's own timeout kill ended the session.
    fn run(&self, request: &SessionRequest) -> Result<SessionEnd, ToolError>;
}

// Item 006: `orq run` up to the RED commit, its ports and its checks.
impl ItemSpec {
    /// The item file's path, relative to the project. `new` leaves it `None`.
    pub fn with_path(mut self, path: &str) -> ItemSpec {
        self.path = Some(path.to_owned());
        self
    }
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }
}

/// Port: what orq reads from version control. Never gains a required method.
/// Paths are relative to the checkout's top folder.
pub trait VcsRead {
    /// The checkout git lists for this branch, if any.
    fn checkout_of(&self, _branch: &str) -> Result<Option<PathBuf>, ToolError> {
        Ok(None)
    }

    /// The checkout's top folder, absolute. `Failed` when the project is not that folder.
    fn root(&self) -> Result<PathBuf, ToolError>;
    /// The branch checked out. `Failed` on a detached HEAD.
    fn current_branch(&self) -> Result<String, ToolError>;
    fn branch_exists(&self, name: &str) -> Result<bool, ToolError>;
    /// Every path that differs in the index or the working tree, untracked included,
    /// ignored excluded, both sides of a rename; sorted.
    fn changed_paths(&self) -> Result<Vec<String>, ToolError>;
    /// Every path changed on HEAD since its merge base with `base`; sorted.
    fn changed_since(&self, base: &str) -> Result<Vec<String>, ToolError>;
    /// Whether `path` is a file in HEAD's tree.
    fn is_committed(&self, path: &str) -> Result<bool, ToolError>;
    fn tag_exists(&self, name: &str) -> Result<bool, ToolError> {
        let _ = name;
        Err(ToolError::Failed {
            what: "git show-ref".into(),
            detail: "this VcsRead port does not read tags".into(),
        })
    }
}

/// Port: what orq changes in version control. Never gains a required method.
pub trait VcsWrite {
    /// Creates `name` at HEAD and checks it out.
    fn create_branch(&self, name: &str) -> Result<(), ToolError>;
    /// Stages every change of the working tree, untracked included, ignored excluded.
    fn stage_all(&self) -> Result<(), ToolError>;
    /// Commits the index. The hooks run; a three-line tool refusal printed by a hook is `Refused`.
    fn commit(&self, message: &str) -> Result<(), ToolError>;
}

/// Port: Shipcraft's phase briefs. Never gains a required method.
pub trait ShipcraftBriefs {
    /// The text of `.shipcraft/briefs/<phase>.md`; `Ok(None)` when it does not exist.
    /// Never runs the program.
    fn brief(&self, phase: Phase) -> Result<Option<String>, ToolError>;
}

/// Port: `shipcraft red`. Never gains a required method.
pub trait ShipcraftRed {
    /// Runs `shipcraft red` in the project and returns the lock path it prints.
    fn red(&self) -> Result<String, ToolError>;
    fn red_fix(&self, fix: &ShippedFix) -> Result<String, ToolError> {
        let _ = fix;
        Err(ToolError::Failed {
            what: "shipcraft red --fix".into(),
            detail: "this ShipcraftRed port does not run shipcraft red --fix".into(),
        })
    }
}

/// The ports `run_red` uses. Never grows.
pub struct RunPorts<'a> {
    shipcraft: &'a dyn ShipcraftRead,
    briefs: &'a dyn ShipcraftBriefs,
    red: &'a dyn ShipcraftRed,
    items: &'a dyn ItemSource,
    vcs: &'a dyn VcsRead,
    vcs_write: &'a dyn VcsWrite,
    agents: &'a dyn AgentRunner,
}
impl<'a> RunPorts<'a> {
    pub fn new(
        shipcraft: &'a dyn ShipcraftRead,
        briefs: &'a dyn ShipcraftBriefs,
        red: &'a dyn ShipcraftRed,
        items: &'a dyn ItemSource,
        vcs: &'a dyn VcsRead,
        vcs_write: &'a dyn VcsWrite,
        agents: &'a dyn AgentRunner,
    ) -> RunPorts<'a> {
        Self {
            shipcraft,
            briefs,
            red,
            items,
            vcs,
            vcs_write,
            agents,
        }
    }
}

/// Where `run_red` stopped: state green, after the RED commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedRun {
    item: ItemSpec,
    branch: String,
    lock: String,
}
impl RedRun {
    pub fn item(&self) -> &ItemSpec {
        &self.item
    }
    /// "item/<id>-<slug>".
    pub fn branch(&self) -> &str {
        &self.branch
    }
    /// The open lock the RED commit added, as `shipcraft status` prints it.
    pub fn lock(&self) -> &str {
        &self.lock
    }
}

/// Where a refusal of `run_red` happens: before the item's branch exists, or after.
enum Stage<'s> {
    BeforeBranch,
    AfterBranch { base: &'s str, branch: &'s str },
}
impl Stage<'_> {
    /// The Next line of a refusal orq writes itself after the branch exists (choice 17),
    /// or `before` when the branch does not exist yet.
    fn next(&self, before: &str) -> String {
        match self {
            Stage::BeforeBranch => before.to_owned(),
            Stage::AfterBranch { base, branch } => format!(
                "set aside the session's files (git stash push --include-untracked), then git switch {base} && git branch -D {branch} to start over (this drops any commit on {branch}), or finish the item by hand on {branch}"
            ),
        }
    }
    fn refuse(&self, what: &str, why: &str, before: &str) -> Refusal {
        Refusal::new("shipmaster", what, why, &self.next(before))
    }
    /// A port error of `orq run` (git, the agent runner, `shipcraft red`), as choice 17 says.
    fn tool(&self, error: ToolError) -> Refusal {
        let timed_out = error.timed_out();
        let refusal = match error {
            ToolError::Refused(refusal) => refusal,
            ToolError::Missing { program } => self.refuse(
                &format!("{program} is not installed or not on PATH"),
                &format!("shipmaster run starts {program} and could not find it"),
                &format!("install {program} or put it on PATH, then run again"),
            ),
            ToolError::Failed { what, detail }
            | ToolError::TimedOut { what, detail }
            | ToolError::Cancelled { what, detail } => self.refuse(
                &format!("{what} failed"),
                &detail,
                &format!("fix what {what} reported, then run again"),
            ),
        };
        deadline_coded(timed_out, refusal)
    }
}

/// A failed `create_branch` (item 059): a `Failed` (or, item 078, `TimedOut`) switch that left `branch` checked out is
/// refused after the branch; anything else, or a read that fails, before it.
fn switch_refusal(error: ToolError, vcs: &dyn VcsRead, base: &str, branch: &str) -> Refusal {
    let made = matches!(
        error,
        ToolError::Failed { .. } | ToolError::TimedOut { .. } | ToolError::Cancelled { .. }
    ) && vcs.current_branch().is_ok_and(|current| current == branch);
    if made {
        Stage::AfterBranch { base, branch }.tool(error)
    } else {
        Stage::BeforeBranch.tool(error)
    }
}

/// `item-<id>-<slug>.md` with a non-empty slug: the slug.
pub(crate) fn slug<'p>(file_name: &'p str, id: &str) -> Option<&'p str> {
    file_name
        .strip_prefix("item-")?
        .strip_prefix(id)?
        .strip_prefix('-')?
        .strip_suffix(".md")
        .filter(|slug| !slug.is_empty())
}

/// Where the lanes tell the attempt journal about a session (item 012). `run_item` and the
/// earlier entry points pass [`NoRows`], so they keep their port calls; `run_journaled`
/// passes its own, which appends the rows. Each `Err` is refused by the caller as a port
/// error after the branch (item 006 choice 17).
trait Rows {
    /// Right before a session starts. `red`: the RED's lock and commit a GREEN starts from.
    fn start(
        &mut self,
        phase: Phase,
        role: &Role,
        red: Option<(&str, Option<Sha>)>,
    ) -> Result<(), ToolError>;
    /// The session that started last ended so.
    fn session(&mut self, end: &SessionEnd);
    /// The phase's fact was reached. `red`: the RED's lock and commit, on a RED's row.
    fn ok(&mut self, red: Option<(&str, Option<Sha>)>) -> Result<(), ToolError>;
    /// The git dir every session request carries (item 013 choice 8); `None` leaves the
    /// requests as the earlier entry points make them.
    fn session_dir(&self) -> Option<&Path> {
        None
    }
    /// The fix hook of `run_with_fixes` (item 015); `None` for every earlier entry point, whose
    /// PR stage keeps item 009's refusals.
    fn fixes(&mut self) -> Option<&mut dyn Fixes> {
        None
    }
    /// The run's round caps (item 020); `CAPS` for every entry point but `run_with_fixes`.
    fn caps(&self) -> Caps {
        CAPS
    }
    /// The merge wait's limit in minutes and the clock it is read by (item 020); `None`: no
    /// limit.
    fn merge_wait(&self) -> Option<(u32, &dyn WallClock)> {
        None
    }
    /// Who hears of a cap and of the merge wait (item 020); `None`: nobody.
    fn notifier(&self) -> Option<&dyn Notifier> {
        None
    }
    /// Item 018: the session's context pack, built and kept right after its `started` line
    /// and before its start row; its text is the session's prompt. `Ok(None)` without packs:
    /// the caller builds today's prompt. `red`: the lock and RED commit a GREEN starts from.
    fn pack(
        &mut self,
        _kind: PackKind,
        _spec: &ItemSpec,
        _path: &str,
        _red: Option<(&str, Option<Sha>)>,
        _progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<String>, Refusal> {
        Ok(None)
    }
    /// Item 037: the wrong-test repair hook of `run_with_fixes` with `with_repairs`; `None`
    /// for every other entry point, whose GREEN keeps item 007's prompt, calls and rows.
    fn repairs(&mut self) -> Option<&mut dyn Repairs> {
        None
    }
    /// Item 050: the draft's start row, before its first step; it never takes the pending
    /// pack and never changes the session that started last. `Ok` without draft rows.
    fn draft_start(&mut self, _role: &Role) -> Result<(), ToolError> {
        Ok(())
    }
    /// Item 050: the draft's end row, once per started row, after its readings are kept.
    /// Failures print a line; nothing without a draft start row.
    fn draft_end(&mut self, _end: DraftEnd, _progress: &mut dyn FnMut(&RunEvent)) {}
    /// Item 145: right before a session, `request` with the note its start row took, and the
    /// line that says so. Without a carried note, `request` as it is.
    fn noted(
        &mut self,
        request: SessionRequest,
        _progress: &mut dyn FnMut(&RunEvent),
    ) -> SessionRequest {
        request
    }
}

/// Item 037: what the GREEN steps ask of the wrong-test repair.
pub(crate) trait Repairs {
    /// `<root>/orq-wrong-test.json`, read through the report port.
    fn read(&self, root: &Path) -> Result<Option<WrongTestReport>, ToolError>;
    /// The GREEN that started last left `report`: its row, then the repair up to the restore
    /// (item 037's steps 1 to 10), or its refusal. Every final message and quoted line of a
    /// stop is printed before the refusal is returned.
    fn repair(
        &mut self,
        report: &WrongTestReport,
        at: &ReportAt<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<(), Refusal>;
}

/// Item 037: where the reporting GREEN stopped.
pub(crate) struct ReportAt<'r> {
    pub(crate) root: &'r Path,
    pub(crate) base: &'r str,
    pub(crate) branch: &'r str,
    pub(crate) lock: &'r str,
    /// The RED commit the GREEN started from, as `head` printed it.
    pub(crate) red: &'r str,
    pub(crate) agent: &'r str,
    pub(crate) how: &'r str,
    pub(crate) end: &'r SessionEnd,
    /// The GREEN committed after the RED commit.
    pub(crate) moved: bool,
    /// Item 043: the paths step 9 listed after the GREEN.
    pub(crate) listed: &'r [String],
}

/// Item 037: a session's final message as progress lines, after `orq: <label> final message:`.
pub(crate) fn final_message(label: &str, end: &SessionEnd, progress: &mut dyn FnMut(&RunEvent)) {
    if let Some(message) = end.final_message() {
        progress(&RunEvent::Line(format!(
            "shipmaster: {label} final message:"
        )));
        for line in message.lines() {
            progress(&RunEvent::Line(shown_line(line)));
        }
    }
}

/// Item 037: a port error's detail on one line, control characters dropped.
pub(crate) fn error_detail(error: &ToolError) -> String {
    let detail = match error {
        ToolError::Failed { detail, .. }
        | ToolError::TimedOut { detail, .. }
        | ToolError::Cancelled { detail, .. } => detail.clone(),
        ToolError::Missing { program } => format!("{program} is not installed or not on PATH"),
        ToolError::Refused(refusal) => refusal.text().lines().next().unwrap_or("").to_owned(),
    };
    detail
        .chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}

/// A phase's session request, with the session dir `rows` gives.
fn session_request(rows: &dyn Rows, request: SessionRequest) -> SessionRequest {
    match rows.session_dir() {
        Some(dir) => request.with_session_dir(dir),
        None => request,
    }
}

/// How a lane reaches the item's branch.
enum Entry {
    /// Item 006's checkout, then the branch created: every entry point but `run_resumable`.
    Checkout,
    /// The checkout `run_resumable` already read; the branch is still to create.
    Checked(Checkout),
    /// The item's branch, checked out and resumed (item 013): no branch to create, the item's
    /// lines already printed, and the tracked item rebuilt from the decision.
    Resumed { checkout: Checkout, tracked: Item },
}

/// The plan `dry_run` gave, and how the lane reaches the item's branch.
struct Begin {
    plan: Plan,
    entry: Entry,
}
impl Begin {
    /// Item 006's checkout, then the branch created.
    fn fresh(plan: Plan) -> Begin {
        Begin {
            plan,
            entry: Entry::Checkout,
        }
    }
    /// The checkout and the branch: read, given, or resumed. `None` when the branch is to be
    /// created; else the tracked item a resume rebuilt.
    fn checkout(
        self,
        base: &str,
        vcs: &dyn VcsRead,
    ) -> Result<(Plan, Checkout, Option<Item>), Refusal> {
        let Begin { plan, entry } = self;
        match entry {
            Entry::Checkout => {
                let checkout = checkout(&plan, base, vcs)?;
                Ok((plan, checkout, None))
            }
            Entry::Checked(checkout) => Ok((plan, checkout, None)),
            Entry::Resumed { checkout, tracked } => Ok((plan, checkout, Some(tracked))),
        }
    }
}

/// No journal: every row is dropped.
struct NoRows;
impl Rows for NoRows {
    fn start(
        &mut self,
        _phase: Phase,
        _role: &Role,
        _red: Option<(&str, Option<Sha>)>,
    ) -> Result<(), ToolError> {
        Ok(())
    }
    fn session(&mut self, _end: &SessionEnd) {}
    fn ok(&mut self, _red: Option<(&str, Option<Sha>)>) -> Result<(), ToolError> {
        Ok(())
    }
}

/// `.shipcraft/locks/<name>.json`, with no `/` in `<name>`.
pub fn is_lock_path(path: &str) -> bool {
    path.strip_prefix(".shipcraft/locks/")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|name| !name.is_empty() && !name.contains('/'))
}

/// Item 048: a lock path's file name without `.json` (`.shipcraft/locks/<id>.json` gives `<id>`).
pub(crate) fn lock_id(lock: &str) -> &str {
    let name = lock.rsplit('/').next().unwrap_or(lock);
    name.strip_suffix(".json").unwrap_or(name)
}

/// How a session ended, for the progress line and the refusals.
fn session_how(end: &SessionEnd, timeout: Duration) -> String {
    if end.timed_out() {
        format!("timed out after {} s", timeout.as_secs())
    } else {
        match end.exit_code() {
            Some(code) => format!("exit {code}"),
            None => "ended by a signal".to_owned(),
        }
    }
}

/// `orq run` without `--dry-run`, up to the RED commit, in the order under Behavior.
/// `progress` gets each progress line, without a newline, as it happens.
pub fn run_red(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    ports: &RunPorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<RedRun, Refusal> {
    let progress = &mut |event: &RunEvent| progress(&event.to_string());
    let plan = dry_run(project, item, ports.shipcraft, ports.items)?;
    let red = red_steps(
        Begin::fresh(plan),
        base,
        timeout,
        ports,
        None,
        &mut NoRows,
        progress,
    )?;
    let path = red.path();
    progress(&RunEvent::Line(
        "shipmaster: stopped at green: shipmaster run starts the GREEN session in a later version"
            .to_owned(),
    ));
    progress(&RunEvent::Line(format!(
        "shipmaster: next: start the GREEN session by hand as AGENTS.md says, with the [roles] green agent ({}), .shipcraft/briefs/green.md, and the frozen interface of {path} in its prompt",
        red.plan.green()
    )));
    Ok(RedRun {
        item: red.plan.item().clone(),
        branch: red.branch,
        lock: red.lock,
    })
}

/// What the RED steps leave: state green, after the RED fact.
struct RedDone {
    plan: Plan,
    branch: String,
    root: PathBuf,
    lock: String,
    /// Read only when the caller asked for it, right after the RED brief.
    green_brief: Option<String>,
    tracked: Item,
    /// Item 049: the draft started beside the RED, if any.
    draft: Option<Started>,
    /// Item 049: the RED session's final message, for the join note.
    red_report: Option<String>,
}
impl RedDone {
    fn path(&self) -> &str {
        // The RED steps refuse an item with no path before the branch.
        self.plan.item().path().unwrap_or_default()
    }
}

/// What item 006's steps 3 to 9 read before any change: the branch name and the root.
struct Checkout {
    branch: String,
    root: PathBuf,
}

/// Item 006's steps 3 to 9, on either lane: the path and the branch name, the root, the
/// current branch, a clean tree, the item file committed, no open lock in the plan's status,
/// and no existing branch. Reads nothing else and changes nothing.
fn checkout(plan: &Plan, base: &str, vcs: &dyn VcsRead) -> Result<Checkout, Refusal> {
    match checkout_in(plan, base, vcs, false)? {
        Checked::Fresh(checkout) | Checked::Resume(checkout) => Ok(checkout),
    }
}

/// Item 006's step 3: the item file's path and the branch `item/<id>-<slug>`, with its three
/// refusals (no path, outside the project, not named `item-<id>-<slug>.md`).
fn item_branch(spec: &ItemSpec) -> Result<(&str, String), Refusal> {
    let id = spec.id();
    let before = Stage::BeforeBranch;
    let path = spec.path().ok_or_else(|| {
        before.refuse(
            &format!("item {id} has no file path"),
            "the branch name and the session's prompt are made from the item file's path",
            "give the item's id or the path to its file inside the project",
        )
    })?;
    if path.starts_with('/') || path.split('/').any(|part| part == "..") {
        return Err(before.refuse(
            &format!("item file {path} is outside the project"),
            "shipmaster run commits the item's work in the project, so its file must be inside it",
            "move the item file under the project's docs/items, commit it, then run again",
        ));
    }
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let slug = slug(file_name, id).ok_or_else(|| {
        before.refuse(
            &format!("item file {path} is not named item-<id>-<slug>.md"),
            "the item's branch is item/<id>-<slug>, made from the file name",
            &format!("rename the file to item-{id}-<slug>.md, commit it, then run again"),
        )
    })?;
    Ok((path, format!("item/{id}-{slug}")))
}

/// What item 006's checkout found: a fresh item, or (only for a resumable run) the item's
/// own branch checked out.
enum Checked {
    Fresh(Checkout),
    Resume(Checkout),
}

/// Item 006's steps 3 to 9. With `resumable` (item 013 choices 1 and 11), the item's branch
/// checked out is `Resume` right after the current branch is read, and an existing branch
/// with `base` checked out has `run_resumable`'s own refusal.
fn checkout_in(
    plan: &Plan,
    base: &str,
    vcs: &dyn VcsRead,
    resumable: bool,
) -> Result<Checked, Refusal> {
    let before = Stage::BeforeBranch;
    let (path, branch) = item_branch(plan.item())?;

    // Item 006's steps 3 to 9. The checkout, read before any change.
    let root = vcs.root().map_err(|e| before.tool(e))?;
    let current = vcs.current_branch().map_err(|e| before.tool(e))?;
    if resumable && current == branch {
        return Ok(Checked::Resume(Checkout { branch, root }));
    }
    if current != base {
        return Err(before.refuse(
            &format!("shipmaster run starts from {base}, and {current} is checked out"),
            &format!("the item's branch is made from {base}"),
            &format!("git switch {base}, then run again"),
        ));
    }
    let changed = vcs.changed_paths().map_err(|e| before.tool(e))?;
    if !changed.is_empty() {
        return Err(before.refuse(
            "the working tree has changes",
            &format!(
                "shipmaster commits every change the RED session leaves, so the tree must be clean before it starts ({} changed path(s), the first {})",
                changed.len(),
                changed[0]
            ),
            &format!(
                "commit the changes (the item file included) or stash them on {base}, then run again"
            ),
        ));
    }
    if !vcs.is_committed(path).map_err(|e| before.tool(e))? {
        return Err(before.refuse(
            &format!("item file {path} is not committed on {base}"),
            "the item's branch starts at the commit that holds its spec",
            &format!("commit {path} on {base}, then run again"),
        ));
    }
    let open = plan.status().open_locks();
    if !open.is_empty() {
        return Err(before.refuse(
            &format!("open locks on {base}: {}", open.join(", ")),
            "a run beside an open lock cannot tell its own RED lock from the old one",
            "finish the item that opened the lock (its GREEN closes it), then run again",
        ));
    }
    if vcs.branch_exists(&branch).map_err(|e| before.tool(e))? {
        if resumable {
            // Item 141: the branch checked out in another checkout names `--worktree`.
            if let Ok(Some(at)) = vcs.checkout_of(&branch) {
                return Err(checked_out_elsewhere(plan, base, &branch, &root, &at));
            }
            return Err(Refusal::new(
                "shipmaster",
                &format!("branch {branch} already exists, and {base} is checked out"),
                "shipmaster run resumes an item only on its own branch",
                &format!(
                    "git switch {branch}, then run shipmaster run again; or start over with git branch -D {branch} (this drops any commit on it)"
                ),
            ));
        }
        return Err(Refusal::new(
            "shipmaster",
            &format!("branch {branch} already exists"),
            "shipmaster run creates the item's branch, and no run can resume yet",
            &format!(
                "start over with git branch -D {branch} (this drops any commit on it), or finish the item by hand on {branch}"
            ),
        ));
    }
    Ok(Checked::Fresh(Checkout { branch, root }))
}

/// Item 141: the refusal of an existing branch that git lists as checked out in `at`.
/// The item is named as the person named it: a path (it holds `/` or ends in `.md`) as the
/// item file's path, else the id, as `run_in_worktree` names it for its inner run.
fn checked_out_elsewhere(plan: &Plan, base: &str, branch: &str, root: &Path, at: &Path) -> Refusal {
    let spec = plan.item();
    let by_path = plan.arg.contains('/') || plan.arg.ends_with(".md");
    let item = match spec.path() {
        Some(path) if by_path => path,
        _ => spec.id(),
    };
    let quoted = |text: &str| pending_shell_quote(&crate::resume::clean(text));
    let root = quoted(&root.display().to_string());
    let item = quoted(item);
    let at = crate::resume::clean(&at.display().to_string());
    Refusal::new(
        "shipmaster",
        &format!("branch {branch} already exists, and {base} is checked out"),
        &format!(
            "{branch} is checked out in {at}, and git refuses to switch to it or delete it from here"
        ),
        &format!(
            "run shipmaster run {root} {item} --worktree, with the other flags of this run; it goes on there when that is shipmaster's own worktree for the item, and otherwise says what to do"
        ),
    )
}

/// The GREEN brief, or item 007's refusal when it is missing.
fn green_brief(ports: &RunPorts<'_>) -> Result<String, Refusal> {
    let before = Stage::BeforeBranch;
    ports
        .briefs
        .brief(Phase::Green)
        .map_err(|e| before.tool(e))?
        .ok_or_else(|| {
            before.refuse(
                "no GREEN brief (.shipcraft/briefs/green.md)",
                "the GREEN session's prompt starts with Shipcraft's GREEN brief",
                "run `shipcraft init` (or update Shipcraft) so it writes .shipcraft/briefs/green.md, then run again",
            )
        })
}

/// Item 006's steps 2 to 19, from the plan `dry_run` gave (step 1), up to and including the
/// progress line `orq: red committed: lock <lock>`. With `green`, the GREEN brief is read
/// right after the RED brief, and a missing one is refused before the branch.
fn red_steps(
    begin: Begin,
    base: &str,
    timeout: Duration,
    ports: &RunPorts<'_>,
    green: Option<&GreenPorts<'_>>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<RedDone, Refusal> {
    let before = Stage::BeforeBranch;

    // 2. Lane.
    match (begin.plan.item().lane(), begin.plan.red()) {
        (Lane::Behavior, Some(_)) => {}
        _ => {
            return Err(before.refuse(
                &format!(
                    "item {} is on the mechanical lane, which shipmaster run does not take yet",
                    begin.plan.item().id()
                ),
                "a mechanical change is committed directly, so its branch and its commit are one step",
                "commit it directly once its tests pass, as AGENTS.md's mechanical lane says",
            ));
        }
    }

    // 3 to 9. The checkout, read before any change (or read already, or resumed).
    let (plan, Checkout { branch, root }, resumed) = begin.checkout(base, ports.vcs)?;
    let spec = plan.item();
    let id = spec.id();
    let path = spec.path().unwrap_or_default();

    // 9b. The release a shipped fix names is a tag in this clone (item 040), checked before
    // every RED session, a resumed one too: the journal outlives branches and worktrees, so
    // an earlier attempt says nothing about today's tag. On a resumed item's branch, T1's
    // Next would dirty its tree (item 013's rule (b)), so the resumed Next sends the edit to
    // the base and starts the branch over, which has no commit yet.
    if let Some(tag) = spec.shipped_fix().and_then(ShippedFix::release) {
        let tag = tag.as_str();
        if !ports.vcs.tag_exists(tag).map_err(|e| before.tool(e))? {
            let next = match &resumed {
                None => format!(
                    "fetch the project's tags (git fetch --tags), or write in the Fixes release: line of {path} the tag of the release that shipped the defect, or unknown, and commit it on {base}, then run again"
                ),
                Some(_) => format!(
                    "fetch the project's tags (git fetch --tags) and run again, or write in the Fixes release: line of {path} the tag of the release that shipped the defect, or unknown, and commit it on {base}, not on {branch}; then, as {branch} has no commit yet, delete it if it still exists (git switch {base} && git branch -D {branch}, or, in a worktree, git worktree remove it first), then run again"
                ),
            };
            return Err(before.refuse(
                &format!(
                    "item {id} names release {tag} in its Fixes release: line, and this clone has no tag {tag}"
                ),
                "the lock records that release, and a release with no tag in this clone is a typo or a tag not fetched yet",
                &next,
            ));
        }
    }

    // 10. The briefs.
    let brief = ports
        .briefs
        .brief(Phase::Red)
        .map_err(|e| before.tool(e))?
        .ok_or_else(|| {
            before.refuse(
                "no RED brief (.shipcraft/briefs/red.md)",
                "the RED session's prompt starts with Shipcraft's RED brief",
                "run `shipcraft init` (or update Shipcraft) so it writes .shipcraft/briefs/red.md, then run again",
            )
        })?;
    let green_brief = if green.is_some() {
        Some(green_brief(ports)?)
    } else {
        None
    };

    // 11. The branch, and the facts it gives; a resumed item's branch exists already.
    let tracked = match resumed {
        Some(tracked) => tracked,
        None => {
            ports
                .vcs_write
                .create_branch(&branch)
                .map_err(|e| switch_refusal(e, ports.vcs, base, &branch))?;
            let mut tracked = Item::tracked(Lane::Behavior, rows.caps());
            progress(&RunEvent::Line(format!(
                "shipmaster: item {id}: {}",
                spec.title()
            )));
            progress(&RunEvent::BranchCreated {
                branch: branch.to_string(),
                base: base.to_string(),
            });
            tracked.apply(Fact::Started);
            tracked.apply(Fact::SpecReady);
            tracked
        }
    };

    // Item 049: the draft beside the RED, from the commit the RED starts from.
    let draft = green.and_then(|g| g.draft);
    let started = draft.and_then(|draft| {
        // Item 050: the draft's start row comes first; without it, no draft.
        if let Err(e) = rows.draft_start(plan.green()) {
            not_started(&error_detail(&e), progress);
            return None;
        }
        let ask = DraftAsk {
            role: plan.green(),
            prompt: PhasePrompt::new(
                Phase::Green,
                green_brief.as_deref().unwrap_or_default(),
                spec,
                path,
            )
            .with_draft()
            .to_string(),
            id,
            timeout,
        };
        match draft.start(&ask, progress) {
            Ok(started) => Some(started),
            Err(detail) => {
                rows.draft_end(DraftEnd::not_started(&detail), progress);
                None
            }
        }
    });
    let at = RedAt {
        plan,
        branch,
        root,
        brief,
        green_brief,
        tracked,
    };
    match red_session(at, base, timeout, ports, rows, progress) {
        Ok(mut done) => {
            done.draft = started;
            Ok(done)
        }
        Err(refusal) => {
            if let (Some(draft), Some(started)) = (draft, &started) {
                draft.stop(started, progress);
                rows.draft_end(DraftEnd::stopped(), progress);
            }
            Err(refusal)
        }
    }
}

/// What the RED steps read before the RED session (item 049 splits them there).
struct RedAt {
    plan: Plan,
    branch: String,
    root: PathBuf,
    brief: String,
    green_brief: Option<String>,
    tracked: Item,
}

/// Item 006's steps 12 to 19: the RED session, then the RED fact.
fn red_session(
    at: RedAt,
    base: &str,
    timeout: Duration,
    ports: &RunPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<RedDone, Refusal> {
    let RedAt {
        plan,
        branch,
        root,
        brief,
        green_brief,
        mut tracked,
    } = at;
    let spec = plan.item();
    let path = spec.path().unwrap_or_default();
    let id = spec.id();
    // The RED steps refuse an item with no RED role before the branch.
    let red_role = &plan.red().cloned().unwrap_or_else(|| plan.green().clone());
    let after = Stage::AfterBranch {
        base,
        branch: &branch,
    };

    // 12 and 13. The RED session.
    progress(&RunEvent::RedStarted {
        role: red_role.to_string(),
    });
    let prompt = match rows.pack(PackKind::Red, spec, path, None, progress)? {
        Some(text) => text,
        None => PhasePrompt::new(Phase::Red, &brief, spec, path).to_string(),
    };
    let request = session_request(
        &*rows,
        SessionRequest::new(red_role, Phase::Red, &root, &prompt, timeout),
    );
    rows.start(Phase::Red, red_role, None)
        .map_err(|e| after.tool(e))?;
    let request = rows.noted(request, progress);
    let end = ports.agents.run(&request).map_err(|e| after.tool(e))?;
    rows.session(&end);
    let how = session_how(&end, request.timeout());
    progress(&RunEvent::Line(format!("shipmaster: red ended: {how}")));
    let agent = &red_role.agent;
    let red_report = end.final_message().map(str::to_owned);

    // 14. Still on the item's branch.
    let current = ports.vcs.current_branch().map_err(|e| after.tool(e))?;
    if current != branch {
        return Err(after.refuse(
            &format!("the red session left {branch}: {current} is checked out"),
            "shipmaster commits the RED only on the item's branch",
            "",
        ));
    }

    // 15. What the session left, by the facts.
    let committed = ports.vcs.changed_since(base).map_err(|e| after.tool(e))?;
    let dirty = ports.vcs.changed_paths().map_err(|e| after.tool(e))?;
    let orq_commits = match (committed.is_empty(), dirty.is_empty()) {
        (true, true) => {
            return Err(after.refuse(
                &format!("the red session changed nothing ({agent}, {how})"),
                "no commit on the item's branch and no change in the working tree",
                "",
            ));
        }
        (false, false) => {
            return Err(after.refuse(
                &format!("the red session left a partial RED ({agent}, {how})"),
                &format!(
                    "it committed {} path(s) and left {} changed path(s) uncommitted, and shipmaster never commits after a RED commit",
                    committed.len(),
                    dirty.len()
                ),
                "",
            ));
        }
        (false, true) => false,
        (true, false) => true,
    };

    if orq_commits {
        let locks: Vec<&String> = dirty.iter().filter(|p| is_lock_path(p)).collect();
        for lock in &locks {
            if ports.vcs.is_committed(lock).map_err(|e| after.tool(e))? {
                return Err(after.refuse(
                    &format!("the red session changed {lock}, which shipmaster never commits"),
                    "locks are written only by Shipcraft, and that lock is already on the base",
                    "",
                ));
            }
        }
        // 16. A session that left the lock to the handover.
        if locks.is_empty() {
            match spec.shipped_fix() {
                Some(fix) => {
                    let lock = ports.red.red_fix(fix).map_err(|e| after.tool(e))?;
                    progress(&RunEvent::Line(format!("shipmaster: {fix}: locked {lock}")));
                }
                None => {
                    let lock = ports.red.red().map_err(|e| after.tool(e))?;
                    progress(&RunEvent::Line(format!(
                        "shipmaster: shipcraft red: locked {lock}"
                    )));
                }
            }
        }
        // 17. The handover commit; the hooks run.
        let message = format!("test: RED for item {id}");
        ports.vcs_write.stage_all().map_err(|e| after.tool(e))?;
        ports
            .vcs_write
            .commit(&message)
            .map_err(|e| after.tool(e))?;
        progress(&RunEvent::Line(format!("shipmaster: commit: {message}")));
    }

    // 18. The RED fact.
    if orq_commits
        && !ports
            .vcs
            .changed_paths()
            .map_err(|e| after.tool(e))?
            .is_empty()
    {
        return Err(after.refuse(
            "the working tree has changes after the RED commit",
            "the RED commit must hold every change of the session",
            "",
        ));
    }
    let committed = ports.vcs.changed_since(base).map_err(|e| after.tool(e))?;
    let status = ports.shipcraft.status().map_err(|e| after.tool(e))?;
    let locks: Vec<&str> = status
        .open_locks()
        .iter()
        .filter(|lock| committed.contains(lock))
        .map(String::as_str)
        .collect();
    let lock = match locks[..] {
        [lock] => lock,
        [] => {
            return Err(after.refuse(
                &format!("no open lock committed on {branch}"),
                "a RED commit holds the tests and the open lock `shipcraft red` wrote",
                "",
            ));
        }
        _ => {
            return Err(after.refuse(
                &format!(
                    "more than one open lock committed on {branch}: {}",
                    locks.join(", ")
                ),
                "a RED commit opens exactly one lock",
                "",
            ));
        }
    };

    // 19. State green.
    tracked.apply(Fact::RedCommitted);
    progress(&RunEvent::Line(format!(
        "shipmaster: red committed: lock {lock}"
    )));
    let lock = lock.to_owned();
    Ok(RedDone {
        plan,
        branch,
        root,
        lock,
        green_brief,
        tracked,
        draft: None,
        red_report,
    })
}

// Item 007: `orq run` through the GREEN, up to the closed lock.

/// Port: what orq reads of the commit history. Never gains a required method.
pub trait VcsHistory {
    /// HEAD's full commit id.
    fn head(&self) -> Result<String, ToolError>;
    /// Whether `commit`, a full commit id (40 or 64 hex digits, as `head` returns),
    /// is HEAD or one of its ancestors. Anything else is `Ok(false)`.
    fn contains(&self, commit: &str) -> Result<bool, ToolError>;
    /// The paths HEAD's own commit changed against its parent (all its files for a
    /// first commit). A merge at HEAD is not covered.
    fn changed_by_head(&self) -> Result<Vec<String>, ToolError>;
}

/// The ports `run_green` uses: `run_red`'s ports, the history and, with `with_check`,
/// item 048's check (opt-in). Never gains a required part.
pub struct GreenPorts<'a> {
    run: &'a RunPorts<'a>,
    history: &'a dyn VcsHistory,
    check: Option<&'a dyn ShipcraftCheck>,
    /// Item 049: the draft beside the RED and the join.
    draft: Option<DraftPorts<'a>>,
}
impl<'a> GreenPorts<'a> {
    pub fn new(run: &'a RunPorts<'a>, history: &'a dyn VcsHistory) -> GreenPorts<'a> {
        Self {
            run,
            history,
            check: None,
            draft: None,
        }
    }
    /// Item 048: when a GREEN session that exited 0 within its time committed and left
    /// only the RED's lock open, orq runs `check` and commits the close it stages.
    /// Without it, nothing changes.
    pub fn with_check(self, check: &'a dyn ShipcraftCheck) -> GreenPorts<'a> {
        Self {
            check: Some(check),
            ..self
        }
    }
}

/// Where `run_green` stopped: state pr, after the GREEN commit, with the RED's lock closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GreenRun {
    item: ItemSpec,
    branch: String,
    lock: String,
}
impl GreenRun {
    pub fn item(&self) -> &ItemSpec {
        &self.item
    }
    /// "item/<id>-<slug>".
    pub fn branch(&self) -> &str {
        &self.branch
    }
    /// The RED's lock, now closed, as `shipcraft status` printed it when it was open.
    pub fn lock(&self) -> &str {
        &self.lock
    }
}

/// A line of a session's final message, safe to print after `orq: > `: every control
/// character but tab dropped, so it cannot move the cursor or forge an `orq:` line.
fn shown_line(line: &str) -> String {
    let line: String = line
        .chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect();
    if line.is_empty() {
        "shipmaster: >".to_owned()
    } else {
        format!("shipmaster: > {line}")
    }
}

/// `orq run` without `--dry-run`: the RED, then the GREEN, up to the closed lock,
/// in the order under Behavior. `timeout` applies to each session.
/// `progress` gets each progress line, without a newline, as it happens.
pub fn run_green(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    ports: &GreenPorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<GreenRun, Refusal> {
    let progress = &mut |event: &RunEvent| progress(&event.to_string());
    let plan = dry_run(project, item, ports.run.shipcraft, ports.run.items)?;
    let green = green_steps(
        Begin::fresh(plan),
        base,
        timeout,
        ports,
        &mut NoRows,
        progress,
    )?;
    let branch = green.branch;
    progress(&RunEvent::Line(
        "shipmaster: stopped at pr: shipmaster run opens the PR in a later version".to_owned(),
    ));
    progress(&RunEvent::Line(format!(
        "shipmaster: next: run shipcraft pr on {branch} to open the PR"
    )));
    Ok(GreenRun {
        item: green.plan.item().clone(),
        branch,
        lock: green.lock,
    })
}

/// What the GREEN steps leave: state pr, with the RED's lock closed.
struct GreenDone {
    plan: Plan,
    branch: String,
    lock: String,
    tracked: Item,
}

/// Item 007's steps 1 to 12, from the plan `dry_run` gave, up to and including the progress
/// line `orq: green committed: lock <lock> closed`.
fn green_steps(
    begin: Begin,
    base: &str,
    timeout: Duration,
    ports: &GreenPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<GreenDone, Refusal> {
    // 1 to 3. The RED, with the GREEN brief read before the branch.
    let red = red_steps(begin, base, timeout, ports.run, Some(ports), rows, progress)?;
    green_after_red(red, base, timeout, ports, rows, progress)
}

/// Item 007's steps 4 to 12, after the RED: the RED commit read, then the GREEN session and
/// its facts, up to and including `orq: green committed: lock <lock> closed`. A resumed GREEN
/// (item 013) starts here from a `RedDone` its caller built from the branch's facts.
fn green_after_red(
    red: RedDone,
    base: &str,
    timeout: Duration,
    ports: &GreenPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<GreenDone, Refusal> {
    let mut state = DraftState {
        pending: red.draft.clone(),
        joined: None,
    };
    let result = green_loop(red, base, timeout, ports, rows, progress, &mut state);
    if let Some(draft) = ports.draft {
        // Item 049: a refusal before the join stops the draft; after the joined GREEN's
        // steps, the draft's folder is removed or kept.
        if let Some(started) = &state.pending {
            draft.stop(started, progress);
            rows.draft_end(DraftEnd::stopped(), progress);
        }
        if let Some((started, left)) = state.joined.take() {
            draft.after_green(&started, result.is_ok(), &left, progress);
        }
    }
    result
}

/// Item 049: the draft between the RED and the joined GREEN's end.
struct DraftState {
    /// Started and not joined yet.
    pending: Option<Started>,
    /// Joined, with the paths the join left out, until the joined GREEN's steps end.
    joined: Option<(Started, Vec<String>)>,
}

/// `green_after_red`'s steps, with the draft's join after step 4 of the first GREEN.
fn green_loop(
    red: RedDone,
    base: &str,
    timeout: Duration,
    ports: &GreenPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
    state: &mut DraftState,
) -> Result<GreenDone, Refusal> {
    let run = ports.run;
    let history = ports.history;
    let RedDone {
        plan,
        branch,
        root,
        lock,
        green_brief,
        mut tracked,
        draft: _,
        red_report,
    } = red;
    let spec = plan.item();
    let id = spec.id();
    let path = spec.path().unwrap_or_default();
    let green_brief = green_brief.unwrap_or_default();
    let after = Stage::AfterBranch {
        base,
        branch: &branch,
    };

    loop {
        // 4. The RED commit, read before the GREEN starts; the RED's row ends with it (item 012
        // choice 17), or with the lock alone when the read fails. After a repair (item 037),
        // the redo commit, which ends the repair RED's row.
        let red = match history.head() {
            Ok(red) => red,
            Err(e) => {
                rows.ok(Some((&lock, None))).map_err(|e| after.tool(e))?;
                return Err(after.tool(e));
            }
        };
        let red_commit = Sha::parse(&red);
        rows.ok(Some((&lock, red_commit)))
            .map_err(|e| after.tool(e))?;

        // Item 049: the join, before the first GREEN; every other GREEN of a drafted run
        // starts from the RED commit.
        let suffix = match (ports.draft, state.pending.take()) {
            (Some(draft), Some(started)) => {
                let at = JoinAt {
                    root: &root,
                    branch: &branch,
                    lock: &lock,
                    path,
                    timeout,
                    red_report: red_report.as_deref(),
                };
                let (joined, end) = draft.join(&started, &at, progress);
                rows.draft_end(end, progress);
                match joined? {
                    Joined::Laid { note, left } => {
                        state.joined = Some((started, left));
                        Some(note)
                    }
                    Joined::Skipped => Some(RED_START_LINE.to_owned()),
                }
            }
            (Some(_), None) => Some(RED_START_LINE.to_owned()),
            (None, _) => None,
        };

        // 5 and 6. The GREEN session.
        let green_role = plan.green();
        progress(&RunEvent::GreenStarted {
            role: green_role.to_string(),
        });
        let red_start = Some((lock.as_str(), red_commit));
        let prompt = match rows.pack(PackKind::Green, spec, path, red_start, progress)? {
            Some(text) => text,
            None => {
                let prompt = PhasePrompt::new(Phase::Green, &green_brief, spec, path);
                match rows.repairs() {
                    Some(_) => prompt.with_wrong_test_report().to_string(),
                    None => prompt.to_string(),
                }
            }
        };
        let prompt = match suffix {
            Some(suffix) => format!("{prompt}\n\n{suffix}"),
            None => prompt,
        };
        let request = session_request(
            &*rows,
            SessionRequest::new(green_role, Phase::Green, &root, &prompt, timeout),
        );
        // 4a (item 037). A report already there is never this GREEN's.
        if let Some(repairs) = rows.repairs() {
            match repairs.read(&root) {
                Ok(None) => {}
                Ok(Some(_)) => return Err(stale_report(&root, None)),
                Err(e) => return Err(stale_report(&root, Some(&e))),
            }
        }
        rows.start(Phase::Green, green_role, Some((&lock, red_commit)))
            .map_err(|e| after.tool(e))?;
        let request = rows.noted(request, progress);
        let end = run.agents.run(&request).map_err(|e| after.tool(e))?;
        rows.session(&end);
        let how = session_how(&end, request.timeout());
        progress(&RunEvent::Line(format!("shipmaster: green ended: {how}")));

        // 7 to 11. The facts, never the session's words; its final message precedes a refusal.
        let facts = GreenFacts {
            ports,
            after: &after,
            branch: &branch,
            lock: &lock,
            id,
            red: &red,
            agent: &green_role.agent,
            how: &how,
            end: &end,
        };
        let repairs = rows.repairs().map(|repairs| &*repairs);
        let (report, moved, listed) = match facts.check(repairs, &root, progress) {
            Ok(None) => break,
            Ok(Some(reported)) => reported,
            Err(refusal) => {
                final_message("green", &end, progress);
                return Err(refusal);
            }
        };
        if let (Some(draft), Some((started, left))) = (ports.draft, state.joined.take()) {
            draft.after_green(&started, false, &left, progress);
        }

        // Item 037: the GREEN reported a wrong test; the repair, then a new GREEN.
        let at = ReportAt {
            root: &root,
            base,
            branch: &branch,
            lock: &lock,
            red: &red,
            agent: &green_role.agent,
            how: &how,
            end: &end,
            moved,
            listed: &listed,
        };
        match rows.repairs() {
            Some(repairs) => repairs.repair(&report, &at, progress)?,
            // A report is read only through the hook, so it is there.
            None => return Err(after.refuse("no wrong-test repair hook", "", "")),
        }
    }

    // 12. State pr.
    tracked.apply(Fact::GreenCommitted);
    progress(&RunEvent::Line(format!(
        "shipmaster: green committed: lock {lock} closed"
    )));
    rows.ok(None).map_err(|e| after.tool(e))?;
    Ok(GreenDone {
        plan,
        branch,
        lock,
        tracked,
    })
}

/// Item 037's W13: a report file already at the top of the checkout before a GREEN starts.
fn stale_report(root: &Path, error: Option<&ToolError>) -> Refusal {
    let detail = error.map_or(String::new(), |e| format!("; {}", error_detail(e)));
    Refusal::new(
        "shipmaster",
        &format!(
            "{WRONG_TEST_FILE} is already at the top of {} before the green session starts",
            root.display()
        ),
        &format!(
            "shipmaster reads that file only as the report of the GREEN that runs next{detail}"
        ),
        "move it away (the report of an earlier session), then run shipmaster run again",
    )
}

/// What `run_green` checks after the GREEN session ended (its steps 7 to 11).
struct GreenFacts<'f> {
    ports: &'f GreenPorts<'f>,
    after: &'f Stage<'f>,
    branch: &'f str,
    lock: &'f str,
    id: &'f str,
    red: &'f str,
    agent: &'f str,
    how: &'f str,
    end: &'f SessionEnd,
}
impl GreenFacts<'_> {
    /// `Ok(Some((report, moved, listed)))` when the session left a wrong-test report (item 037's step
    /// 9a, read only through `repairs`): nothing is staged, and the caller runs the repair.
    fn check(
        &self,
        repairs: Option<&dyn Repairs>,
        root: &Path,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<(WrongTestReport, bool, Vec<String>)>, Refusal> {
        let (vcs, history, after) = (self.ports.run.vcs, self.ports.history, self.after);
        let (branch, agent, how) = (self.branch, self.agent, self.how);

        // 7. Still on the item's branch.
        let current = vcs.current_branch().map_err(|e| after.tool(e))?;
        if current != branch {
            return Err(after.refuse(
                &format!("the green session left {branch}: {current} is checked out"),
                "shipmaster reads the GREEN's facts only on the item's branch",
                "",
            ));
        }

        // 8. The RED commit is still on the branch.
        let head = history.head().map_err(|e| after.tool(e))?;
        let moved = head != self.red;
        if moved && !history.contains(self.red).map_err(|e| after.tool(e))? {
            return Err(after.refuse(
                &format!(
                    "the green session rewrote {branch}: the RED commit {} is no longer on it",
                    self.red
                ),
                "a GREEN adds commits after the RED commit and never rewrites it",
                "",
            ));
        }

        // 9. What the session left, by the facts (choice 6's table).
        let dirty = vcs.changed_paths().map_err(|e| after.tool(e))?;

        // 9a (item 037). The report file is the fact, whatever git lists or the exit was.
        if let Some(repairs) = repairs {
            match repairs.read(root) {
                Ok(None) => {}
                Ok(Some(report)) => return Ok(Some((report, moved, dirty))),
                Err(e) => {
                    return Err(Refusal::new(
                        "shipmaster",
                        &format!(
                            "the green session left {WRONG_TEST_FILE}, and shipmaster cannot read it ({agent}, {how})"
                        ),
                        &format!(
                            "{}; shipmaster commits no GREEN that left a report",
                            error_detail(&e)
                        ),
                        &format!(
                            "read the file and the session's final message above; repair the test as AGENTS.md says, or remove the file and start the GREEN again by hand on {branch}"
                        ),
                    ));
                }
            }
        }

        let orq_commits = match (moved, dirty.is_empty()) {
            (false, true) => return Err(self.nothing()),
            (true, false) => {
                return Err(after.refuse(
                    &format!("the green session left a partial GREEN ({agent}, {how})"),
                    &format!(
                        "it committed after the RED commit and left {} changed path(s) uncommitted, and shipmaster cannot tell which belong with its commits",
                        dirty.len()
                    ),
                    "",
                ));
            }
            (true, true) => false,
            (false, false) => true,
        };

        if orq_commits {
            if self.end.timed_out() || self.end.exit_code() != Some(0) {
                return Err(after.refuse(
                    &format!("the green session left changes and no commit ({agent}, {how})"),
                    "shipmaster commits a GREEN's files only after a session that exited 0 within its time",
                    "",
                ));
            }
            if let Some(lock) = dirty.iter().find(|p| is_lock_path(p)) {
                return Err(after.refuse(
                    &format!("the green session changed {lock}, which shipmaster never commits"),
                    "a GREEN never writes a lock: only Shipcraft's hook closes one",
                    "",
                ));
            }
            // 10. The GREEN commit; the hooks run.
            let message = format!("feat: GREEN for item {}", self.id);
            let write = self.ports.run.vcs_write;
            write.stage_all().map_err(|e| after.tool(e))?;
            write.commit(&message).map_err(|e| after.tool(e))?;
            progress(&RunEvent::Line(format!("shipmaster: commit: {message}")));
        }

        // 11. The lock-closed fact.
        self.lock_closed(orq_commits, true, progress).map(|()| None)
    }

    /// Row (c): no commit after the RED commit and a clean tree.
    fn nothing(&self) -> Refusal {
        let (branch, agent, how) = (self.branch, self.agent, self.how);
        let next = if self.end.final_message().is_some() {
            format!(
                "read the green session's final message above; if it reports a wrong test, repair it as AGENTS.md says, otherwise start the GREEN again by hand on {branch}"
            )
        } else {
            format!(
                "the green session left no final message; start the GREEN again by hand on {branch} with the [roles] green agent"
            )
        };
        Refusal::new(
            "shipmaster",
            &format!("the green session changed nothing ({agent}, {how})"),
            "no commit after the RED commit and no change in the working tree; a GREEN that finds a locked test wrong stops and reports it",
            &next,
        )
    }

    /// Choice 7, in its order: a clean tree after orq's commit, the lock in HEAD's tree, no
    /// open lock for `shipcraft status`, and HEAD's own commit the one that closed the lock.
    /// With `check` (item 048), a lock the session's own commit left open is checked once
    /// outside the session and, when Shipcraft closes it, committed.
    fn lock_closed(
        &self,
        orq_committed: bool,
        check: bool,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<(), Refusal> {
        let (vcs, after, branch, lock) = (self.ports.run.vcs, self.after, self.branch, self.lock);
        if orq_committed && !vcs.changed_paths().map_err(|e| after.tool(e))?.is_empty() {
            return Err(after.refuse(
                "the working tree has changes after the GREEN commit",
                "the GREEN commit must hold every change of the session",
                "",
            ));
        }
        if !vcs.is_committed(lock).map_err(|e| after.tool(e))? {
            return Err(after.refuse(
                &format!("lock {lock} is not committed on {branch}"),
                "the RED's lock must stay in the branch's tree for Shipcraft to judge it",
                "",
            ));
        }
        let status = self
            .ports
            .run
            .shipcraft
            .status()
            .map_err(|e| after.tool(e))?;
        let open = status.open_locks();
        if open.iter().any(|open| open == lock) {
            let what = format!("lock {lock} is still open after the green commit");
            let why =
                "Shipcraft's commit hook keeps a lock open while one of its locked cases fails";
            if orq_committed {
                return Err(Refusal::new(
                    "shipmaster",
                    &what,
                    why,
                    &format!(
                        "HEAD is shipmaster's commit feat: GREEN for item {} with the green session's files; if the session reported a wrong test, undo that commit with git reset --soft HEAD~1 and repair the test as AGENTS.md says, otherwise fix the code on {branch} and commit again",
                        self.id
                    ),
                ));
            }
            let port = self.ports.check.filter(|_| {
                check && open.len() == 1 && !self.end.timed_out() && self.end.exit_code() == Some(0)
            });
            let Some(port) = port else {
                return Err(after.refuse(&what, why, ""));
            };
            let mut timed_out = false;
            let detail = match port.check() {
                Ok(LockCheck::Closes { lock: closes }) if closes == lock => {
                    self.close_lock(progress)?;
                    return self.lock_closed(false, false, progress);
                }
                Ok(LockCheck::Closes { lock }) => {
                    format!("all locked cases pass; lock {lock} closes in this commit")
                }
                Ok(LockCheck::StaysOpen { lock }) => {
                    format!("locked cases still fail; lock {lock} stays open")
                }
                // Item 139: the end of what the check printed, already masked, on stdout.
                Ok(LockCheck::StillFails { lock, output }) => {
                    progress(&RunEvent::Line(
                        "shipmaster: outside the session, shipcraft check printed:".to_owned(),
                    ));
                    for line in &output {
                        progress(&RunEvent::Line(shown_line(line)));
                    }
                    format!(
                        "locked cases still fail; lock {lock} stays open; the run's lines above show the end of what it printed"
                    )
                }
                Ok(LockCheck::NoOpenLock) => "no open lock; commit allowed".to_owned(),
                Err(e) => {
                    timed_out = e.timed_out();
                    error_detail(&e)
                }
            };
            return Err(deadline_coded(
                timed_out,
                after.refuse(
                    &what,
                    &format!(
                        "{why}; shipcraft check outside the session: {}",
                        resume::clean(&detail)
                    ),
                    "",
                ),
            ));
        }
        if !open.is_empty() {
            return Err(after.refuse(
                &format!("open locks after the green commit: {}", open.join(", ")),
                "a GREEN closes only its RED's lock, and no other lock may be open on the branch",
                "",
            ));
        }
        let changed = self
            .ports
            .history
            .changed_by_head()
            .map_err(|e| after.tool(e))?;
        if !changed.iter().any(|path| path == lock) {
            return Err(after.refuse(
                &format!("HEAD on {branch} is not the commit that closed lock {lock}"),
                "Shipcraft's hook judges no commit made after a lock closes",
                "",
            ));
        }
        Ok(())
    }

    /// Item 048: commits the closed lock `shipcraft check` staged, when git lists only it.
    fn close_lock(&self, progress: &mut dyn FnMut(&RunEvent)) -> Result<(), Refusal> {
        let (vcs, after, branch, lock) = (self.ports.run.vcs, self.after, self.branch, self.lock);
        let changed = vcs.changed_paths().map_err(|e| after.tool(e))?;
        if changed.len() != 1 || changed[0] != lock {
            let first = changed
                .first()
                .map(|path| format!(", the first {}", resume::clean(path)))
                .unwrap_or_default();
            return Err(after.refuse(
                &format!("shipcraft check did not leave only lock {lock} changed on {branch}"),
                &format!(
                    "shipmaster commits only the closed lock that shipcraft check staged; git lists {} changed path(s){first}",
                    changed.len()
                ),
                "",
            ));
        }
        let message = format!("chore(shipcraft): close lock {}", lock_id(lock));
        self.ports
            .run
            .vcs_write
            .commit(&message)
            .map_err(|e| after.tool(e))?;
        progress(&RunEvent::Line(format!(
            "shipmaster: shipcraft check: lock {lock} closes"
        )));
        progress(&RunEvent::Line(format!("shipmaster: commit: {message}")));
        Ok(())
    }
}

/// The refusal `orq run` writes when SIGINT, SIGTERM or SIGHUP interrupts it (item 008
/// choice 9). `signal` is the signal's name as written ("SIGINT"); `session` is the phase and
/// agent of the session that was stopped, or `None`; `branch` is the item's branch once it
/// was created, else `None`; `base` is used only with a branch. Pure: reads nothing.
pub fn interrupted_refusal(
    signal: &str,
    session: Option<(Phase, &str)>,
    branch: Option<&str>,
    base: &str,
) -> Refusal {
    let why = match session {
        Some((phase, agent)) => format!(
            "shipmaster got {signal} during the {} session ({agent}) and stopped that session's process group",
            phase.name()
        ),
        None => format!("shipmaster got {signal} while no agent session ran"),
    };
    let stage = match branch {
        Some(branch) => Stage::AfterBranch { base, branch },
        None => Stage::BeforeBranch,
    };
    stage.refuse(
        "shipmaster run was interrupted",
        &why,
        "run shipmaster run again; if it refuses because the item's branch exists, follow its Next line",
    )
}

// Item 009: `orq run` through `shipcraft pr`, the CI and review facts and the merge wait.
pub mod paths;
mod pr;
pub use pr::*;
impl Sha {
    /// The id as lowercase hex digits, 40 or 64 of them.
    pub fn as_str(&self) -> &str {
        // `parse` stores only lowercase ASCII hex digits, so this is always UTF-8.
        std::str::from_utf8(&self.digits[..usize::from(self.len)]).unwrap_or_default()
    }
}

mod journal;
pub use journal::*;

mod resume;
pub use resume::*;

mod fix;
pub use fix::*;

mod worktree;
pub use worktree::*;

mod pack;
pub use pack::*;

mod numbers;
pub use numbers::*;
mod draft_trial;
mod slots;
pub use slots::*;
mod slotted;
pub use slotted::*;
mod item_lock;
pub use item_lock::*;
mod status;
pub use status::*;
mod queue_loop;
pub use queue_loop::*;
mod stale_base;
pub use stale_base::*;
mod lock_areas;
pub use lock_areas::*;
mod card;
pub use card::*;
mod pending;
pub use pending::*;

/// The default round caps for a run.
pub const DEFAULT_CAPS: Caps = Caps { ci: 2, review: 2 };

/// Item 072: the value rule of `--merge-wait=<minutes>` (item 020), for `orq run` and the queue
/// file: one to five ASCII digits, 0 to 10080. Any other text is `None`.
pub fn merge_wait_minutes(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|minutes| *minutes <= 10080)
}

/// Why a run asks for a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NoticeKind {
    CiCap,
    ReviewCap,
    MergeWait,
    MergeTimeout,
    /// Item 070: a wait that `orq pending` lists, with no PR.
    Pending,
}
impl NoticeKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::CiCap => "ci-cap",
            Self::ReviewCap => "review-cap",
            Self::MergeWait => "merge-wait",
            Self::MergeTimeout => "merge-timeout",
            Self::Pending => "pending",
        }
    }
}
/// Closed facts about a request for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    kind: NoticeKind,
    item: String,
    number: u64,
    url: String,
    head: Sha,
    has_pr: bool,
}
impl Notice {
    /// Item 070: a wait that `orq pending` lists, named by its id, with no PR.
    pub fn pending(id: &str) -> Self {
        Self {
            kind: NoticeKind::Pending,
            item: id.into(),
            number: 0,
            url: String::new(),
            head: Sha::forty_zeros(),
            has_pr: false,
        }
    }
    /// Item 070: false for a `pending` notice.
    pub fn has_pr(&self) -> bool {
        self.has_pr
    }
    pub fn new(kind: NoticeKind, item: &str, number: u64, url: &str, head: Sha) -> Self {
        Self {
            kind,
            item: item.into(),
            number,
            url: url.into(),
            head,
            has_pr: true,
        }
    }
    pub fn kind(&self) -> NoticeKind {
        self.kind
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn head(&self) -> Sha {
        self.head
    }
}
/// Port: tells a person; errors do not change the run's result.
pub trait Notifier {
    fn notify(&self, notice: &Notice) -> Result<(), ToolError>;
}

mod queue;
pub use queue::*;

mod queue_source;
pub use queue_source::*;

mod repair;
pub use repair::*;

mod shipped_fix;
pub use shipped_fix::*;

mod delivery;
pub use delivery::*;
mod outside_waits;
pub use outside_waits::*;

mod draft;
pub use draft::*;

mod run_event;
pub use run_event::*;

/// Item 117: `orq watch --json`'s document.
pub const WATCH_SCHEMA: &str = "shipmaster-watch";
pub const WATCH_VERSION: u32 = 1;

mod close;
pub use close::*;

mod actions;
pub use actions::*;

impl SessionRequest {
    /// Item 145: what follows the prompt on standard input. `new` leaves it `None`; `prompt()`
    /// does not change.
    pub fn with_input(mut self, input: &str) -> Self {
        self.input = Some(input.to_owned());
        self
    }
    pub fn input(&self) -> Option<&str> {
        self.input.as_deref()
    }
}

mod ready;
pub use ready::*;
mod item_new;
pub use item_new::*;
mod item_ready;
pub use item_ready::*;

// Item 163: one queue per project.
pub mod project_lock;
pub use project_lock::*;

// Item 164: an imported queue file is refused.
mod imported_queue;
pub use imported_queue::*;
