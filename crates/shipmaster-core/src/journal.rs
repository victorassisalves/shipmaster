//! Item 012: the attempt journal's pure rows and its ports (choices 8 and 13).
use crate::*;
use std::fmt;
use std::path::{Path, PathBuf};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    millis: u64,
}
/// 9999-12-31T23:59:59.999Z, the last instant the written form holds.
const MAX_MILLIS: u64 = 253_402_300_799_999;
const DAY_MILLIS: u64 = 86_400_000;

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's `days_from_civil`).
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    // Only years from 1970 reach here, so every value stays unsigned.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year / 400;
    let year_of_era = year - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a day count since 1970-01-01: (year, month, day).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Timestamp {
    /// A value past 9999-12-31T23:59:59.999Z is held as that instant.
    pub fn from_unix_millis(millis: u64) -> Timestamp {
        Self {
            millis: millis.min(MAX_MILLIS),
        }
    }
    pub fn unix_millis(self) -> u64 {
        self.millis
    }
    /// Exactly the written form, a real date, years 1970 to 9999; anything else is `None`.
    pub fn parse(text: &str) -> Option<Timestamp> {
        let bytes = text.as_bytes();
        if bytes.len() != 24 {
            return None;
        }
        // Every position is a digit but these, which must be exactly this byte.
        let fixed = [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
            (23, b'Z'),
        ];
        for (index, byte) in bytes.iter().enumerate() {
            match fixed.iter().find(|(at, _)| *at == index) {
                Some((_, want)) if byte != want => return None,
                Some(_) => {}
                None if !byte.is_ascii_digit() => return None,
                None => {}
            }
        }
        let number = |from: usize, to: usize| {
            bytes[from..to]
                .iter()
                .fold(0u64, |n, digit| n * 10 + u64::from(digit - b'0'))
        };
        let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
        let (hour, minute, second, millis) = (
            number(11, 13),
            number(14, 16),
            number(17, 19),
            number(20, 23),
        );
        if !(1970..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || day < 1
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return None;
        }
        let days = days_from_civil(year, month, day);
        let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
        Some(Timestamp {
            millis: seconds * 1000 + millis,
        })
    }
}
impl fmt::Display for Timestamp {
    /// `YYYY-MM-DDTHH:MM:SS.mmmZ`, in UTC.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = civil_from_days(self.millis / DAY_MILLIS);
        let in_day = self.millis % DAY_MILLIS;
        let (hour, minute) = (in_day / 3_600_000, in_day / 60_000 % 60);
        let (second, millis) = (in_day / 1000 % 60, in_day % 1000);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"
        )
    }
}
pub trait WallClock {
    fn now(&self) -> Timestamp;
}
pub trait VcsDirs {
    fn git_dir(&self) -> Result<PathBuf, ToolError>;
    fn common_dir(&self) -> Result<PathBuf, ToolError>;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AttemptResult {
    Ok,
    WrongTest,
    Refused,
    Failed,
    Interrupted,
}
impl AttemptResult {
    const ALL: [AttemptResult; 5] = [
        AttemptResult::Ok,
        AttemptResult::WrongTest,
        AttemptResult::Refused,
        AttemptResult::Failed,
        AttemptResult::Interrupted,
    ];
    /// "ok", "wrong_test", "refused", "failed", "interrupted".
    pub fn name(self) -> &'static str {
        match self {
            AttemptResult::Ok => "ok",
            AttemptResult::WrongTest => "wrong_test",
            AttemptResult::Refused => "refused",
            AttemptResult::Failed => "failed",
            AttemptResult::Interrupted => "interrupted",
        }
    }
    /// The inverse of `name`; any other text is `None`.
    pub fn parse(name: &str) -> Option<AttemptResult> {
        Self::ALL.into_iter().find(|result| result.name() == name)
    }
}
impl Phase {
    /// The inverse of `name`: "red", "green", "fix" and "draft"; any other text is `None`
    /// (case counts).
    pub fn parse(name: &str) -> Option<Phase> {
        [Phase::Red, Phase::Green, Phase::Fix, Phase::Draft]
            .into_iter()
            .find(|phase| phase.name() == name)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttemptKey {
    item: String,
    phase: Phase,
    attempt: u32,
}
impl AttemptKey {
    pub fn new(item: &str, phase: Phase, attempt: u32) -> AttemptKey {
        Self {
            item: item.into(),
            phase,
            attempt,
        }
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn attempt(&self) -> u32 {
        self.attempt
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptStart {
    key: AttemptKey,
    role: Role,
    at: Timestamp,
    pack: String,
    red_commit: Option<Sha>,
    lock: Option<String>,
    fix: Option<(FixReason, Sha)>,
    guides: Option<Vec<(String, String)>>,
    repair: Option<Option<Sha>>,
    /// Item 145: the answer this session carries.
    answer: Option<AnswerRef>,
}
impl AttemptStart {
    pub fn with_repair(mut self, stash: Option<Sha>) -> Self {
        self.repair = Some(stash);
        self
    }
    pub fn is_repair(&self) -> bool {
        self.repair.is_some()
    }
    pub fn stash(&self) -> Option<Sha> {
        self.repair.flatten()
    }

    /// The pack's guides: (path, version), kept sorted by path, the first of each path
    /// (item 018 choice 6).
    pub fn with_guides(mut self, guides: &[(&str, &str)]) -> Self {
        let mut kept: Vec<(String, String)> = vec![];
        for (path, version) in guides {
            if !kept.iter().any(|(p, _)| p == path) {
                kept.push(((*path).to_owned(), (*version).to_owned()));
            }
        }
        kept.sort_by(|a, b| a.0.cmp(&b.0));
        self.guides = Some(kept);
        self
    }
    /// `None` until `with_guides` is called.
    pub fn guides(&self) -> Option<&[(String, String)]> {
        self.guides.as_deref()
    }
    /// A fix attempt's reason and the head CI or review judged (item 015 choice 12).
    pub fn with_fix(mut self, reason: FixReason, head: Sha) -> AttemptStart {
        self.fix = Some((reason, head));
        self
    }
    pub fn fix(&self) -> Option<(FixReason, Sha)> {
        self.fix
    }
    pub fn new(key: AttemptKey, role: &Role, at: Timestamp, pack: &str) -> AttemptStart {
        Self {
            key,
            role: role.clone(),
            at,
            pack: pack.into(),
            red_commit: None,
            lock: None,
            fix: None,
            guides: None,
            repair: None,
            answer: None,
        }
    }
    pub fn key(&self) -> &AttemptKey {
        &self.key
    }
    pub fn role(&self) -> &Role {
        &self.role
    }
    pub fn at(&self) -> Timestamp {
        self.at
    }
    pub fn pack(&self) -> &str {
        &self.pack
    }
    pub fn red_commit(&self) -> Option<Sha> {
        self.red_commit
    }
    pub fn lock(&self) -> Option<&str> {
        self.lock.as_deref()
    }
    /// The RED commit a GREEN starts from (item 012 choice 17).
    pub fn with_red_commit(mut self, commit: Sha) -> Self {
        self.red_commit = Some(commit);
        self
    }
    /// The RED's lock a GREEN starts from, as `shipcraft status` prints it.
    pub fn with_lock(mut self, lock: &str) -> Self {
        self.lock = Some(lock.to_owned());
        self
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct AttemptEnd {
    key: AttemptKey,
    at: Timestamp,
    result: AttemptResult,
    exit_code: Option<i32>,
    timed_out: bool,
    session_id: Option<String>,
    tokens: Tokens,
    cost_usd: Option<f64>,
    red_commit: Option<Sha>,
    lock: Option<String>,
    fix_commit: Option<Sha>,
    wrong_test: Option<(String, String)>,
    join: Option<DraftJoin>,
}
impl AttemptEnd {
    pub fn with_wrong_test(mut self, test: &str, report: &str) -> Self {
        self.wrong_test = Some((test.into(), report.into()));
        self
    }
    pub fn wrong_test(&self) -> Option<&str> {
        self.wrong_test.as_ref().map(|(test, _)| test.as_str())
    }
    pub fn wrong_test_report(&self) -> Option<&str> {
        self.wrong_test.as_ref().map(|(_, report)| report.as_str())
    }

    /// HEAD after a fix that orq judged good.
    pub fn with_fix_commit(mut self, commit: Sha) -> AttemptEnd {
        self.fix_commit = Some(commit);
        self
    }
    pub fn fix_commit(&self) -> Option<Sha> {
        self.fix_commit
    }
    pub fn new(key: AttemptKey, at: Timestamp, result: AttemptResult) -> AttemptEnd {
        Self {
            key,
            at,
            result,
            exit_code: None,
            timed_out: false,
            session_id: None,
            tokens: Tokens::default(),
            cost_usd: None,
            red_commit: None,
            lock: None,
            fix_commit: None,
            wrong_test: None,
            join: None,
        }
    }
    pub fn key(&self) -> &AttemptKey {
        &self.key
    }
    pub fn at(&self) -> Timestamp {
        self.at
    }
    pub fn result(&self) -> AttemptResult {
        self.result
    }
    pub fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }
    pub fn timed_out(&self) -> bool {
        self.timed_out
    }
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }
    pub fn tokens(&self) -> Tokens {
        self.tokens
    }
    pub fn cost_usd(&self) -> Option<f64> {
        self.cost_usd
    }
    pub fn red_commit(&self) -> Option<Sha> {
        self.red_commit
    }
    pub fn lock(&self) -> Option<&str> {
        self.lock.as_deref()
    }
    /// Copies the exit code, the timeout, the session id, the tokens and the cost.
    pub fn with_session(mut self, end: &SessionEnd) -> Self {
        self.exit_code = end.exit_code();
        self.timed_out = end.timed_out();
        self.session_id = end.session_id().map(str::to_owned);
        self.tokens = end.tokens();
        self.cost_usd = end.cost_usd();
        self
    }
    pub fn with_red_commit(mut self, commit: Sha) -> Self {
        self.red_commit = Some(commit);
        self
    }
    /// The RED's lock, as `shipcraft status` prints it.
    pub fn with_lock(mut self, lock: &str) -> Self {
        self.lock = Some(lock.to_owned());
        self
    }
    pub fn interrupted(start: &AttemptStart, at: Timestamp) -> Self {
        Self::new(start.key().clone(), at, AttemptResult::Interrupted)
    }
}
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum JournalRow {
    Start(AttemptStart),
    End(AttemptEnd),
}
impl JournalRow {
    pub fn key(&self) -> &AttemptKey {
        match self {
            Self::Start(s) => s.key(),
            Self::End(e) => e.key(),
        }
    }
}
/// Item 065: orq run's record of an item's merged PR, one per item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeRow {
    item: String,
    at: Timestamp,
    pr: u64,
    head: Sha,
    merge_commit: Sha,
    branch: String,
    lock: Option<String>,
}
impl MergeRow {
    pub fn new(
        item: &str,
        at: Timestamp,
        pr: u64,
        head: Sha,
        merge_commit: Sha,
        branch: &str,
        lock: Option<&str>,
    ) -> MergeRow {
        Self {
            item: item.into(),
            at,
            pr,
            head,
            merge_commit,
            branch: branch.into(),
            lock: lock.map(str::to_owned),
        }
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn at(&self) -> Timestamp {
        self.at
    }
    pub fn pr(&self) -> u64 {
        self.pr
    }
    pub fn head(&self) -> Sha {
        self.head
    }
    pub fn merge_commit(&self) -> Sha {
        self.merge_commit
    }
    pub fn branch(&self) -> &str {
        &self.branch
    }
    pub fn lock(&self) -> Option<&str> {
        self.lock.as_deref()
    }
}
/// Item 133: where a migration closing found its evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClosedSource {
    ShipcraftReport,
    Pr,
}
impl ClosedSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::ShipcraftReport => "shipcraft-report",
            Self::Pr => "pr",
        }
    }
    /// Exact names only.
    pub fn parse(name: &str) -> Option<ClosedSource> {
        match name {
            "shipcraft-report" => Some(Self::ShipcraftReport),
            "pr" => Some(Self::Pr),
            _ => None,
        }
    }
    /// A Shipcraft lock id: 1 to 64 ASCII letters, digits, `-` or `_`; a PR number: 1 to 9
    /// ASCII digits, the first not `0`.
    fn takes(self, reference: &str) -> bool {
        let bytes = reference.as_bytes();
        match self {
            Self::ShipcraftReport => {
                (1..=64).contains(&bytes.len())
                    && bytes
                        .iter()
                        .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
            }
            Self::Pr => {
                (1..=9).contains(&bytes.len())
                    && bytes[0] != b'0'
                    && bytes.iter().all(u8::is_ascii_digit)
            }
        }
    }
}
/// Item 133: a `closed` row: an item closed in the migration, on its evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedRow {
    item: String,
    at: Timestamp,
    source: ClosedSource,
    reference: String,
}
impl ClosedRow {
    pub fn new(
        item: &str,
        at: Timestamp,
        source: ClosedSource,
        reference: &str,
    ) -> Option<ClosedRow> {
        if !source.takes(reference) {
            return None;
        }
        Some(Self {
            item: item.into(),
            at,
            source,
            reference: reference.into(),
        })
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn at(&self) -> Timestamp {
        self.at
    }
    pub fn by(&self) -> &'static str {
        "migration"
    }
    pub fn source(&self) -> ClosedSource {
        self.source
    }
    pub fn reference(&self) -> &str {
        &self.reference
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Item 133: the row that shows an item delivered.
pub enum Delivered<'a> {
    Merged(&'a MergeRow),
    Closed(&'a ClosedRow),
}
#[derive(Debug, Clone, PartialEq)]
pub struct JournalRead {
    path: String,
    rows: Vec<JournalRow>,
    skipped: Vec<u64>,
    merges: Vec<(usize, MergeRow)>,
    closures: Vec<(usize, ClosedRow)>,
}
impl JournalRead {
    /// Item 133: every closed row in file order, each with the number of `rows()` read
    /// before it.
    pub fn with_closures(mut self, closures: Vec<(usize, ClosedRow)>) -> JournalRead {
        self.closures = closures;
        self
    }
    pub fn closures(&self) -> &[(usize, ClosedRow)] {
        &self.closures
    }
    /// Item 133: a merged or closed row of `item` counts while no later non-draft row of
    /// it follows; a counting merge wins, else the last counting closing.
    pub fn delivered(&self, item: &str) -> Option<Delivered<'_>> {
        let counts = |at: usize| {
            !self
                .rows
                .iter()
                .skip(at)
                .any(|row| row.key().item() == item && row.key().phase() != Phase::Draft)
        };
        if let Some((_, merge)) = self
            .merges
            .iter()
            .find(|(at, merge)| merge.item() == item && counts(*at))
        {
            return Some(Delivered::Merged(merge));
        }
        self.closures
            .iter()
            .rev()
            .find(|(at, closed)| closed.item() == item && counts(*at))
            .map(|(_, closed)| Delivered::Closed(closed))
    }

    /// Item 065: each item's first merge, in file order, with the number of `rows()` read
    /// before it.
    pub fn with_merges(mut self, merges: Vec<(usize, MergeRow)>) -> JournalRead {
        self.merges = merges;
        self
    }
    pub fn merges(&self) -> &[(usize, MergeRow)] {
        &self.merges
    }

    pub fn new(path: &str, rows: Vec<JournalRow>, skipped: Vec<u64>) -> JournalRead {
        Self {
            path: path.into(),
            rows,
            skipped,
            merges: Vec::new(),
            closures: Vec::new(),
        }
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn rows(&self) -> &[JournalRow] {
        &self.rows
    }
    pub fn skipped(&self) -> &[u64] {
        &self.skipped
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHolder {
    path: String,
    pid: Option<u32>,
    item: Option<String>,
    since: Option<Timestamp>,
}
impl RunHolder {
    pub fn new(path: &str) -> RunHolder {
        Self {
            path: path.into(),
            pid: None,
            item: None,
            since: None,
        }
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
    pub fn item(&self) -> Option<&str> {
        self.item.as_deref()
    }
    pub fn since(&self) -> Option<Timestamp> {
        self.since
    }
    pub fn with_pid(mut self, pid: u32) -> Self {
        self.pid = Some(pid);
        self
    }
    pub fn with_item(mut self, item: &str) -> Self {
        self.item = Some(item.into());
        self
    }
    pub fn with_since(mut self, since: Timestamp) -> Self {
        self.since = Some(since);
        self
    }
}
pub trait Journal {
    fn open(&self, common_dir: &Path) -> Result<JournalRead, ToolError>;
    fn append(&self, row: &JournalRow) -> Result<(), ToolError>;
    /// Item 065: one `merged` row for `run`'s item, stamped by the journal; a second one
    /// for the same item writes nothing.
    fn append_merge(&self, _run: &ItemRun) -> Result<(), ToolError> {
        Ok(())
    }
}
pub trait RunLock {
    fn acquire(
        &self,
        git_dir: &Path,
        item: &str,
        since: Timestamp,
    ) -> Result<Option<RunHolder>, ToolError>;
    fn release(&self);
    /// `true` only when this port knows, without writing anything, that no run holds the lock in
    /// `git_dir`. A port that cannot tell keeps the default, `false`.
    fn free(&self, _git_dir: &Path) -> bool {
        false
    }
}
impl SessionEnd {
    /// Trimmed; empty after that leaves `session_id()` `None`. `new` leaves it `None`.
    pub fn with_session_id(mut self, id: &str) -> SessionEnd {
        let id = id.trim();
        self.session_id = (!id.is_empty()).then(|| id.to_owned());
        self
    }
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }
}

/// Item 050: what became of a draft in one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum JoinOutcome {
    Laid,
    Skipped,
    NotStarted,
    Stopped,
    ApplyFailed,
}
impl JoinOutcome {
    const ALL: [JoinOutcome; 5] = [
        JoinOutcome::Laid,
        JoinOutcome::Skipped,
        JoinOutcome::NotStarted,
        JoinOutcome::Stopped,
        JoinOutcome::ApplyFailed,
    ];
    /// "laid", "skipped", "not_started", "stopped", "apply_failed".
    pub fn name(self) -> &'static str {
        match self {
            JoinOutcome::Laid => "laid",
            JoinOutcome::Skipped => "skipped",
            JoinOutcome::NotStarted => "not_started",
            JoinOutcome::Stopped => "stopped",
            JoinOutcome::ApplyFailed => "apply_failed",
        }
    }
    /// The inverse of `name`; any other text is `None` (case counts).
    pub fn parse(name: &str) -> Option<JoinOutcome> {
        Self::ALL.into_iter().find(|outcome| outcome.name() == name)
    }
}

/// Item 050: the join's facts on a draft's end row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftJoin {
    outcome: JoinOutcome,
    laid: u32,
    conflicts: u32,
    left_out: u32,
    reason: Option<String>,
    readings: Option<String>,
}
impl DraftJoin {
    /// Counts 0, no reason, no readings.
    pub fn new(outcome: JoinOutcome) -> DraftJoin {
        Self {
            outcome,
            laid: 0,
            conflicts: 0,
            left_out: 0,
            reason: None,
            readings: None,
        }
    }
    pub fn with_counts(mut self, laid: u32, conflicts: u32, left_out: u32) -> DraftJoin {
        self.laid = laid;
        self.conflicts = conflicts;
        self.left_out = left_out;
        self
    }
    pub fn with_reason(mut self, reason: &str) -> DraftJoin {
        self.reason = Some(reason.to_owned());
        self
    }
    /// The path of the kept readings.
    pub fn with_readings(mut self, path: &str) -> DraftJoin {
        self.readings = Some(path.to_owned());
        self
    }
    pub fn outcome(&self) -> JoinOutcome {
        self.outcome
    }
    pub fn laid(&self) -> u32 {
        self.laid
    }
    pub fn conflicts(&self) -> u32 {
        self.conflicts
    }
    pub fn left_out(&self) -> u32 {
        self.left_out
    }
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
    pub fn readings(&self) -> Option<&str> {
        self.readings.as_deref()
    }
}
impl AttemptEnd {
    /// Item 050: a draft's end row. `new` leaves it `None`.
    pub fn with_join(mut self, join: DraftJoin) -> AttemptEnd {
        self.join = Some(join);
        self
    }
    pub fn join(&self) -> Option<&DraftJoin> {
        self.join.as_ref()
    }
}
/// Port: keeps a draft's readings (item 050). Never gains a required method.
pub trait ReadingsStore {
    /// Writes `text` to `<common_dir>/orq/items/<item>/draft/readings-<attempt>.md`; that path.
    fn keep_readings(
        &self,
        common_dir: &Path,
        item: &str,
        attempt: u32,
        text: &str,
    ) -> Result<PathBuf, ToolError>;
}

/// Item 145: the answer a start row names: its `at`, its choice and whether it had a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnswerRef {
    at: Timestamp,
    choice: crate::PendingChoice,
    note: bool,
}
impl AnswerRef {
    pub fn new(at: Timestamp, choice: crate::PendingChoice, note: bool) -> Self {
        Self { at, choice, note }
    }
    pub fn at(&self) -> Timestamp {
        self.at
    }
    pub fn choice(&self) -> crate::PendingChoice {
        self.choice
    }
    pub fn note(&self) -> bool {
        self.note
    }
}
impl AttemptStart {
    /// Item 145: the answer the session of this row carries.
    pub fn with_answer(mut self, answer: AnswerRef) -> Self {
        self.answer = Some(answer);
        self
    }
    pub fn answer(&self) -> Option<AnswerRef> {
        self.answer
    }
}
