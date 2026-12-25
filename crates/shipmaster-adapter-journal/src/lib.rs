//! Adapter: the attempt journal and the run lock as files under the git dirs (item 012),
//! behind the core's `Journal` and `RunLock` ports (ADR-004). The journal is JSON Lines at
//! `<common dir>/orq/journal.jsonl`, append-only; the run lock is an OS file lock on
//! `<git dir>/orq/run.lock`, whose text only names the holder.
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

use serde_json::{Map, Value, json};
use shipmaster_core::{
    AnswerRef, AttemptEnd, AttemptKey, AttemptResult, AttemptStart, Clock, ClosedRow, ClosedSource,
    FixReason, ITEM_LOCK_POLL, ITEM_LOCK_TRIES, ItemRun, Journal, JournalRead, JournalRow,
    MergeRow, PendingChoice, Phase, Role, RunHolder, RunLock, SessionEnd, Sha, Timestamp, Tokens,
    ToolError, WallClock,
};
use shipmaster_platform::{OpenFlags, links};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The schema version every row this orq writes carries (item 012 choice 2).
const VERSION: u64 = 1;

/// The most bytes of a `wrong_test` row's test (item 037 choice 10).
const WRONG_TEST_BYTES: usize = 1_024;

/// A row's identity: its kind (start or end) and its key (choice 16).
type Identity = (bool, AttemptKey);

fn identity(row: &JournalRow) -> Option<Identity> {
    match row {
        JournalRow::Start(start) => Some((true, start.key().clone())),
        JournalRow::End(end) => Some((false, end.key().clone())),
        _ => None,
    }
}

/// The opened journal file.
struct Opened {
    file: File,
    shown: String,
}

#[derive(Default)]
struct State {
    journal: Option<Opened>,
    /// Every row identity read at `open` or appended since.
    seen: HashSet<Identity>,
    /// Item 065: every item with a merge row, read at `open` or appended since.
    merged: HashSet<String>,
    /// The start rows this instance appended, in order.
    started: Vec<AttemptStart>,
    /// Set by `end_open_attempt`: nothing is appended after it.
    closed: bool,
    /// The run lock this instance holds.
    lock: Option<File>,
}

/// The attempt journal and the run lock as files under the git dirs (item 012).
pub struct JournalFiles {
    state: Mutex<State>,
    /// What `acquire` sleeps on between its tries (item 035).
    clock: Arc<dyn Clock + Send + Sync>,
    /// Item 096: once set, appends write nothing, the stores refuse and `release` ends the
    /// open attempt first.
    cancel: Option<shipmaster_platform::Cancel>,
}

/// The `Clock` and `WallClock` ports of the system.
pub struct SystemClock;

impl Clock for SystemClock {
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(poll_capped(duration));
    }
}

/// Item 162: `duration`, or the cap `SHIPMASTER_POLL_MS` sets for tests when it is shorter.
/// The variable is read once per process; a value that is not ASCII digits for a number
/// from 250 that fits in 64 bits is as if it were unset (spec-04).
pub fn poll_capped(duration: Duration) -> Duration {
    static CAP: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    match CAP.get_or_init(|| {
        std::env::var_os("SHIPMASTER_POLL_MS").and_then(|value| poll_cap_of(&value))
    }) {
        Some(cap) => duration.min(*cap),
        None => duration,
    }
}

fn poll_cap_of(value: &std::ffi::OsStr) -> Option<Duration> {
    let text = value.to_str()?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis = text.parse::<u64>().ok()?;
    (millis >= 250).then(|| Duration::from_millis(millis))
}

impl WallClock for SystemClock {
    fn now(&self) -> Timestamp {
        system_now()
    }
}

impl Default for JournalFiles {
    fn default() -> JournalFiles {
        JournalFiles {
            state: Mutex::default(),
            clock: Arc::new(SystemClock),
            cancel: None,
        }
    }
}

impl JournalFiles {
    /// Item 096: once cancelled, appends write nothing, the stores refuse and `release` ends
    /// the open attempt first.
    pub fn with_cancel(self, cancel: shipmaster_platform::Cancel) -> JournalFiles {
        JournalFiles {
            cancel: Some(cancel),
            ..self
        }
    }

    /// Item 096: whether the run's cancel is set.
    fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(shipmaster_platform::Cancel::is_cancelled)
    }

    /// Item 096: a store's refusal once the run's cancel is set.
    fn store_gate(&self, what: &str) -> Result<(), ToolError> {
        if self.cancelled() {
            return Err(ToolError::Cancelled {
                what: what.into(),
                detail: "cancelled".into(),
            });
        }
        Ok(())
    }

    pub fn new() -> JournalFiles {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// For the run use case's cancel branch (item 081): ends the last start row this instance
    /// appended that has no end row, as `interrupted` at `at`. Returns whether a row was
    /// written. Afterwards the instance appends nothing more (item 012 choice 12).
    pub fn end_open_attempt(&self, at: Timestamp) -> bool {
        let mut state = self.state();
        if state.closed {
            return false;
        }
        state.closed = true;
        let open = state
            .started
            .iter()
            .rev()
            .find(|start| !state.seen.contains(&(false, start.key().clone())))
            .cloned();
        match open {
            Some(start) => {
                let row = JournalRow::End(AttemptEnd::interrupted(&start, at));
                write_row(&mut state, &row).is_ok()
            }
            None => false,
        }
    }
}

fn journal_error(detail: String) -> ToolError {
    ToolError::Failed {
        what: "journal".into(),
        detail,
    }
}

fn append_error(detail: String) -> ToolError {
    ToolError::Failed {
        what: "journal append".into(),
        detail,
    }
}

fn lock_error(detail: String) -> ToolError {
    ToolError::Failed {
        what: "run lock".into(),
        detail,
    }
}

/// Appends `row` as one write (choice 6): a `\n` first when the file ends in a torn line,
/// then the row and its `\n`; then `sync_data`. A row already seen writes nothing.
fn write_row(state: &mut State, row: &JournalRow) -> Result<(), ToolError> {
    let Some(opened) = &state.journal else {
        return Err(append_error("the journal is not open".into()));
    };
    let Some(identity) = identity(row) else {
        return Err(append_error(
            "a row kind this shipmaster cannot write".into(),
        ));
    };
    if state.seen.contains(&identity) {
        return Ok(());
    }
    let synced = write_line(opened, &row_json(row))?;
    if let JournalRow::Start(start) = row {
        state.started.push(start.clone());
    }
    state.seen.insert(identity);
    synced
}

/// Writes `value` as one line in one write (choice 6): a `\n` first when the file ends in a
/// torn line, then the object and its `\n`; then `sync_data`. `Err` when the line was not
/// written whole; otherwise the sync's result, for a line that counts as appended.
fn write_line(opened: &Opened, value: &Value) -> Result<Result<(), ToolError>, ToolError> {
    let shown = &opened.shown;
    let file = &opened.file;
    let cannot_write = |e: std::io::Error| append_error(format!("cannot write {shown}: {e}"));
    let length = file.metadata().map_err(cannot_write)?.len();
    let mut bytes = Vec::new();
    if length > 0 {
        let mut last = [0u8];
        shipmaster_platform::read_exact_at(file, &mut last, length - 1).map_err(cannot_write)?;
        if last[0] != b'\n' {
            bytes.push(b'\n');
        }
    }
    bytes.extend_from_slice(value.to_string().as_bytes());
    bytes.push(b'\n');
    let written = loop {
        match (&*file).write(&bytes) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            other => break other.map_err(cannot_write)?,
        }
    };
    if written != bytes.len() {
        return Err(append_error(format!(
            "cannot write {shown}: short write ({written} of {} bytes)",
            bytes.len()
        )));
    }
    // Written whole: the line counts as appended even when the sync fails (choice 6).
    Ok(file
        .sync_data()
        .map_err(|e| append_error(format!("cannot sync {shown}: {e}"))))
}

/// Item 065: the system clock as Unix milliseconds, 0 before 1970, as `SystemClock` reads it.
fn system_now() -> Timestamp {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    Timestamp::from_unix_millis(millis)
}

/// Item 065: a `merged` row's nine keys.
fn merge_json(run: &ItemRun, at: Timestamp) -> Value {
    json!({
        "v": VERSION,
        "kind": "merged",
        "item": run.item().id(),
        "at": at.to_string(),
        "pr": run.number(),
        "head": run.head().as_str(),
        "merge_commit": run.merge_commit().as_str(),
        "branch": run.branch(),
        "lock": opt_str(run.lock()),
    })
}

/// Item 065: a `merged` line this orq reads, or `None`. Other keys are ignored.
fn parse_merge(object: &Map<String, Value>) -> Option<MergeRow> {
    if object.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let item = string(object, "item")?;
    let at = Timestamp::parse(object.get("at")?.as_str()?)?;
    let pr = object.get("pr")?.as_u64()?;
    let head = Sha::parse(object.get("head")?.as_str()?)?;
    let merge_commit = Sha::parse(object.get("merge_commit")?.as_str()?)?;
    let branch = string(object, "branch")?;
    let lock = nullable_str(object, "lock")?;
    Some(MergeRow::new(
        &item,
        at,
        pr,
        head,
        merge_commit,
        &branch,
        lock.as_deref(),
    ))
}

/// Item 133: a `closed` line; other keys are ignored.
fn parse_closed(object: &Map<String, Value>) -> Option<ClosedRow> {
    if object.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let item = string(object, "item")?;
    if item.is_empty() || item.chars().any(char::is_control) {
        return None;
    }
    let at = Timestamp::parse(object.get("at")?.as_str()?)?;
    if object.get("by")?.as_str()? != "migration" {
        return None;
    }
    let evidence = object.get("evidence")?.as_object()?;
    let source = ClosedSource::parse(evidence.get("source")?.as_str()?)?;
    ClosedRow::new(&item, at, source, evidence.get("ref")?.as_str()?)
}

fn opt_str(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |text| Value::String(text.to_owned()))
}

fn row_json(row: &JournalRow) -> Value {
    match row {
        JournalRow::Start(start) => {
            let key = start.key();
            let role = start.role();
            let mut row = json!({
                "v": VERSION,
                "kind": "start",
                "item": key.item(),
                "phase": key.phase().name(),
                "attempt": key.attempt(),
                "agent": role.agent,
                "model": opt_str(role.model.as_deref()),
                "effort": opt_str(role.effort.as_deref()),
                "at": start.at().to_string(),
                "pack": start.pack(),
                "red_commit": opt_str(start.red_commit().as_ref().map(Sha::as_str)),
                "lock": opt_str(start.lock()),
            });
            // Item 015 choice 12: only a fix row has these keys.
            if let (Some((reason, head)), Value::Object(object)) = (start.fix(), &mut row) {
                object.insert("reason".into(), json!(reason.name()));
                object.insert("head".into(), json!(head.as_str()));
            }
            // Item 018 choice 6: only a row with a pack has guides.
            if let (Some(guides), Value::Object(object)) = (start.guides(), &mut row) {
                let guides: Map<String, Value> = guides
                    .iter()
                    .map(|(path, version)| (path.clone(), json!(version)))
                    .collect();
                object.insert("guides".into(), Value::Object(guides));
            }
            // Item 037 choice 10: only a repair RED's start row has the stash.
            if let (true, Value::Object(object)) = (start.is_repair(), &mut row) {
                let stash = opt_str(start.stash().as_ref().map(Sha::as_str));
                object.insert("repair".into(), json!({ "stash": stash }));
            }
            // Item 145: only the row of a session that carries an answer names it.
            if let (Some(answer), Value::Object(object)) = (start.answer(), &mut row) {
                object.insert(
                    "answer".into(),
                    json!({
                        "at": answer.at().to_string(),
                        "choice": answer.choice().name(),
                        "note": answer.note(),
                    }),
                );
            }
            row
        }
        JournalRow::End(end) => {
            let key = end.key();
            let tokens = end.tokens();
            let mut row = json!({
                "v": VERSION,
                "kind": "end",
                "item": key.item(),
                "phase": key.phase().name(),
                "attempt": key.attempt(),
                "at": end.at().to_string(),
                "result": end.result().name(),
                "exit": end.exit_code(),
                "timed_out": end.timed_out(),
                "session": opt_str(end.session_id()),
                "tokens": {
                    "input": tokens.input(),
                    "cache_read": tokens.cache_read(),
                    "cache_write": tokens.cache_write(),
                    "output": tokens.output(),
                    "reasoning": tokens.reasoning(),
                },
                "cost_usd": end.cost_usd(),
                "red_commit": opt_str(end.red_commit().as_ref().map(Sha::as_str)),
                "lock": opt_str(end.lock()),
            });
            if let (Some(commit), Value::Object(object)) = (end.fix_commit(), &mut row) {
                object.insert("fix_commit".into(), json!(commit.as_str()));
            }
            // Item 037 choice 10: the reported test and the kept report, never the reason.
            if let (Some(test), Some(report), Value::Object(object)) =
                (end.wrong_test(), end.wrong_test_report(), &mut row)
            {
                object.insert(
                    "wrong_test".into(),
                    json!({ "test": test, "report": report }),
                );
            }
            // Item 050: only a draft's end row has the join's facts.
            if let (Some(join), Value::Object(object)) = (end.join(), &mut row) {
                object.insert(
                    "join".into(),
                    json!({
                        "outcome": join.outcome().name(),
                        "laid": join.laid(),
                        "conflicts": join.conflicts(),
                        "left_out": join.left_out(),
                        "reason": opt_str(join.reason()),
                        "readings": opt_str(join.readings()),
                    }),
                );
            }
            row
        }
        // `identity` refuses any other kind before this is reached.
        _ => Value::Null,
    }
}

/// `null` or a string: `Some(None)` or `Some(Some(text))`; anything else is `None`.
fn nullable_str(object: &Map<String, Value>, key: &str) -> Option<Option<String>> {
    match object.get(key)? {
        Value::Null => Some(None),
        Value::String(text) => Some(Some(text.clone())),
        _ => None,
    }
}

fn string(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key)?.as_str().map(str::to_owned)
}

fn nullable_sha(object: &Map<String, Value>, key: &str) -> Option<Option<Sha>> {
    match nullable_str(object, key)? {
        None => Some(None),
        Some(text) => Sha::parse(&text).map(Some),
    }
}

/// A row this orq reads (choice 7), or `None`.
fn parse_row(object: &Map<String, Value>) -> Option<JournalRow> {
    if object.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let item = string(object, "item")?;
    let phase = Phase::parse(object.get("phase")?.as_str()?)?;
    let attempt = u32::try_from(object.get("attempt")?.as_u64()?).ok()?;
    if attempt == 0 {
        return None;
    }
    let key = AttemptKey::new(&item, phase, attempt);
    let at = Timestamp::parse(object.get("at")?.as_str()?)?;
    let red_commit = nullable_sha(object, "red_commit")?;
    let lock = nullable_str(object, "lock")?;
    match object.get("kind")?.as_str()? {
        "start" => {
            let role = Role {
                agent: string(object, "agent")?,
                model: nullable_str(object, "model")?,
                effort: nullable_str(object, "effort")?,
            };
            let mut start = AttemptStart::new(key, &role, at, object.get("pack")?.as_str()?);
            if let Some(commit) = red_commit {
                start = start.with_red_commit(commit);
            }
            if let Some(lock) = lock {
                start = start.with_lock(&lock);
            }
            // Item 015: a fix start row needs its reason and its judged head.
            if phase == Phase::Fix {
                let reason = FixReason::parse(object.get("reason")?.as_str()?)?;
                let head = Sha::parse(object.get("head")?.as_str()?)?;
                start = start.with_fix(reason, head);
            }
            // Item 018: an object of strings, or a line this orq does not read.
            if let Some(guides) = object.get("guides") {
                let guides = guides.as_object()?;
                let mut pairs: Vec<(&str, &str)> = vec![];
                for (path, version) in guides {
                    pairs.push((path.as_str(), version.as_str()?));
                }
                start = start.with_guides(&pairs);
            }
            // Item 037: `{"stash": <id> | null}`, or a line this orq does not read.
            if let Some(repair) = object.get("repair") {
                let stash = nullable_sha(repair.as_object()?, "stash")?;
                start = start.with_repair(stash);
            }
            // Item 145: `{"at", "choice", "note"}`; a choice this version does not know is a
            // row with no answer (choice 11).
            if let Some(answer) = object.get("answer") {
                let answer = answer.as_object()?;
                let at = Timestamp::parse(answer.get("at")?.as_str()?)?;
                let choice = answer.get("choice")?.as_str()?;
                let note = answer.get("note")?.as_bool()?;
                if let Some(choice) = PendingChoice::parse(choice) {
                    start = start.with_answer(AnswerRef::new(at, choice, note));
                }
            }
            Some(JournalRow::Start(start))
        }
        "end" => {
            let result = AttemptResult::parse(object.get("result")?.as_str()?)?;
            let exit = match object.get("exit")? {
                Value::Null => None,
                value => Some(i32::try_from(value.as_i64()?).ok()?),
            };
            let timed_out = object.get("timed_out")?.as_bool()?;
            let session = nullable_str(object, "session")?;
            let tokens = object.get("tokens")?.as_object()?;
            let count = |name: &str| tokens.get(name)?.as_u64();
            let tokens = Tokens::new(
                count("input")?,
                count("cache_read")?,
                count("cache_write")?,
                count("output")?,
                count("reasoning")?,
            );
            let cost = match object.get("cost_usd")? {
                Value::Null => None,
                value => Some(value.as_f64()?),
            };
            let mut session_end = SessionEnd::new(exit, timed_out).with_tokens(tokens);
            if let Some(session) = session {
                session_end = session_end.with_session_id(&session);
            }
            if let Some(cost) = cost {
                session_end = session_end.with_cost_usd(cost);
            }
            let mut end = AttemptEnd::new(key, at, result).with_session(&session_end);
            if let Some(commit) = red_commit {
                end = end.with_red_commit(commit);
            }
            if let Some(lock) = lock {
                end = end.with_lock(&lock);
            }
            // Item 015: a missing or null fix commit is none; any other value must parse.
            if object.contains_key("fix_commit")
                && let Some(commit) = nullable_sha(object, "fix_commit")?
            {
                end = end.with_fix_commit(commit);
            }
            // Item 037: a non-empty test of at most 1,024 bytes with no control character,
            // and a non-empty report path; any other shape is a line this orq does not read.
            if let Some(wrong_test) = object.get("wrong_test") {
                let wrong_test = wrong_test.as_object()?;
                let test = string(wrong_test, "test")?;
                let report = string(wrong_test, "report")?;
                if test.is_empty()
                    || test.len() > WRONG_TEST_BYTES
                    || test.chars().any(char::is_control)
                    || report.is_empty()
                {
                    return None;
                }
                end = end.with_wrong_test(&test, &report);
            }
            // Item 050: the six keys, present and well typed, or a line this orq does not read.
            if let Some(join) = object.get("join") {
                end = end.with_join(parse_join(join.as_object()?)?);
            }
            Some(JournalRow::End(end))
        }
        _ => None,
    }
}

/// Item 050: an end row's `join`; other keys in it are ignored.
fn parse_join(join: &Map<String, Value>) -> Option<shipmaster_core::DraftJoin> {
    let outcome = shipmaster_core::JoinOutcome::parse(join.get("outcome")?.as_str()?)?;
    let count = |key: &str| u32::try_from(join.get(key)?.as_u64()?).ok();
    let mut parsed = shipmaster_core::DraftJoin::new(outcome).with_counts(
        count("laid")?,
        count("conflicts")?,
        count("left_out")?,
    );
    if let Some(reason) = nullable_str(join, "reason")? {
        parsed = parsed.with_reason(&reason);
    }
    if let Some(readings) = nullable_str(join, "readings")? {
        parsed = parsed.with_readings(&readings);
    }
    Some(parsed)
}

/// A journal's bytes as `parse_bytes` reads them.
struct Parsed {
    rows: Vec<JournalRow>,
    skipped: Vec<u64>,
    seen: HashSet<Identity>,
    /// Item 065: each item's first merge, with the number of rows kept before it.
    merges: Vec<(usize, MergeRow)>,
    merged: HashSet<String>,
    /// Item 133: every closed row, with the number of rows kept before it.
    closures: Vec<(usize, ClosedRow)>,
}

/// The rows of a journal's bytes, as `open` and `read` take them (item 012 choice 7, item 019):
/// lines split at `\n`, an empty line ignored, the first row of each kind and key kept, any
/// other line skipped by its number from 1, and a newer orq's line a failure.
fn parse_bytes(bytes: &[u8], shown: &str) -> Result<Parsed, ToolError> {
    let mut rows = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = HashSet::new();
    let mut merges = Vec::new();
    let mut merged = HashSet::new();
    let mut closures = Vec::new();
    for (index, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let n = index as u64 + 1;
        let row = match serde_json::from_slice::<Value>(line) {
            Ok(Value::Object(object)) => {
                if let Some(v) = object.get("v").and_then(Value::as_u64)
                    && v > VERSION
                {
                    return Err(journal_error(format!(
                        "line {n} of {shown} was written by a newer shipmaster (v {v})"
                    )));
                }
                // Item 065: a merge line; the first of each item is kept.
                if object.get("kind").and_then(Value::as_str) == Some("merged") {
                    match parse_merge(&object) {
                        Some(merge) => {
                            if merged.insert(merge.item().to_owned()) {
                                merges.push((rows.len(), merge));
                            }
                        }
                        None => skipped.push(n),
                    }
                    continue;
                }
                // Item 133: a closed line; every one is kept.
                if object.get("kind").and_then(Value::as_str) == Some("closed") {
                    match parse_closed(&object) {
                        Some(closed) => closures.push((rows.len(), closed)),
                        None => skipped.push(n),
                    }
                    continue;
                }
                parse_row(&object)
            }
            _ => None,
        };
        match row {
            Some(row) => {
                // `parse_row` gives only kinds `identity` knows.
                if let Some(identity) = identity(&row)
                    && seen.insert(identity)
                {
                    rows.push(row);
                }
            }
            None => skipped.push(n),
        }
    }
    Ok(Parsed {
        rows,
        skipped,
        seen,
        merges,
        merged,
        closures,
    })
}

impl Journal for JournalFiles {
    fn open(&self, common_dir: &Path) -> Result<JournalRead, ToolError> {
        let path = common_dir.join("orq").join("journal.jsonl");
        let shown = path.display().to_string();
        let cannot_open = |e: std::io::Error| journal_error(format!("cannot open {shown}: {e}"));
        let refused = |e: links::Refused| journal_error(e.detail(&format!("cannot open {shown}")));
        links::folders(common_dir, "orq").map_err(refused)?;
        let mut file = links::open(
            OpenOptions::new().read(true).append(true).create(true),
            common_dir,
            "orq/journal.jsonl",
            OpenFlags::default(),
        )
        .map_err(refused)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(cannot_open)?;

        let parsed = parse_bytes(&bytes, &shown)?;

        let mut state = self.state();
        state.journal = Some(Opened {
            file,
            shown: shown.clone(),
        });
        state.seen = parsed.seen;
        state.merged = parsed.merged;
        state.started.clear();
        Ok(JournalRead::new(&shown, parsed.rows, parsed.skipped)
            .with_merges(parsed.merges)
            .with_closures(parsed.closures))
    }

    fn append(&self, row: &JournalRow) -> Result<(), ToolError> {
        let mut state = self.state();
        if state.closed || self.cancelled() {
            return Ok(());
        }
        write_row(&mut state, row)
    }

    /// Item 065: one `merged` line per item, stamped with the system clock.
    fn append_merge(&self, run: &ItemRun) -> Result<(), ToolError> {
        let mut state = self.state();
        if state.closed || self.cancelled() {
            return Ok(());
        }
        let Some(opened) = &state.journal else {
            return Err(append_error("the journal is not open".into()));
        };
        let item = run.item().id();
        if state.merged.contains(item) {
            return Ok(());
        }
        let synced = write_line(opened, &merge_json(run, system_now()))?;
        state.merged.insert(item.to_owned());
        synced
    }
}

/// The holder a lock file names, when its text is a holder line choice 3 accepts.
fn holder(path: &Path, text: &[u8]) -> RunHolder {
    let shown = path.display().to_string();
    let empty = RunHolder::new(&shown);
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(text) else {
        return empty;
    };
    let pid = object
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid >= 1);
    let item = object
        .get("item")
        .and_then(Value::as_str)
        .filter(|item| !item.is_empty() && !item.chars().any(char::is_control));
    let since = object
        .get("since")
        .and_then(Value::as_str)
        .and_then(Timestamp::parse);
    match (pid, item, since) {
        (Some(pid), Some(item), Some(since)) => {
            empty.with_pid(pid).with_item(item).with_since(since)
        }
        _ => empty,
    }
}

/// Empties the holder text, then unlocks and closes the file; errors are ignored.
fn release_file(file: File) {
    let _ = file.set_len(0);
    let _ = file.unlock();
}

impl RunLock for JournalFiles {
    fn acquire(
        &self,
        git_dir: &Path,
        item: &str,
        since: Timestamp,
    ) -> Result<Option<RunHolder>, ToolError> {
        // The instance's mutex is held only to release and, at the end, to keep the file:
        // never while `acquire` tries or sleeps (item 035).
        if let Some(file) = self.state().lock.take() {
            release_file(file);
        }
        let path: PathBuf = git_dir.join("orq").join("run.lock");
        let shown = path.display().to_string();
        let cannot_take = |e: std::io::Error| lock_error(format!("cannot take {shown}: {e}"));
        let refused = |e: links::Refused| lock_error(e.detail(&format!("cannot take {shown}")));
        links::folders(git_dir, "orq").map_err(refused)?;
        let mut file = links::open(
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false),
            git_dir,
            "orq/run.lock",
            OpenFlags::default(),
        )
        .map_err(refused)?;
        // Item 035: a shared lock that can be taken means only readers hold the file (item
        // 028's probe), not a run: try again, as item 027's `take` does.
        for n in 1..=ITEM_LOCK_TRIES {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(cannot_take(e)),
            }
            match file.try_lock_shared() {
                Ok(()) => {
                    let _ = file.unlock();
                }
                Err(TryLockError::WouldBlock) => {
                    let mut text = Vec::new();
                    file.read_to_end(&mut text).map_err(cannot_take)?;
                    return Ok(Some(holder(&path, &text)));
                }
                Err(TryLockError::Error(e)) => return Err(cannot_take(e)),
            }
            if n == ITEM_LOCK_TRIES {
                return Err(lock_error(format!(
                    "cannot take {shown}: other processes read it at each of shipmaster's \
                     {ITEM_LOCK_TRIES} tries (lsof lists the processes that have it open; \
                     a stopped shipmaster status is one)"
                )));
            }
            self.clock.sleep(ITEM_LOCK_POLL);
        }
        let line = json!({
            "v": VERSION,
            "pid": std::process::id(),
            "item": item,
            "since": since.to_string(),
        });
        let written = file
            .set_len(0)
            .and_then(|()| file.write_all(format!("{line}\n").as_bytes()));
        if let Err(e) = written {
            release_file(file);
            return Err(cannot_take(e));
        }
        self.state().lock = Some(file);
        Ok(None)
    }

    fn release(&self) {
        // Item 096: a cancelled run's attempt ends as `interrupted` before the lock is free.
        if self.cancelled() {
            self.end_open_attempt(system_now());
        }
        if let Some(file) = self.state().lock.take() {
            release_file(file);
        }
    }
    /// Item 156: free unless item 028's probe, which writes nothing, names a holder, or the
    /// OS lock on `run.lock` is held. The probe passes over an empty file, which a run holds
    /// between taking the lock and writing its line, and between emptying it and letting go.
    fn free(&self, git_dir: &Path) -> bool {
        use shipmaster_core::RunLockProbe;
        if matches!(self.probe_run_lock(git_dir), Ok(Some(_))) {
            return false;
        }
        !run_lock_held(git_dir)
    }
}

/// Item 156: `true` when a regular `run.lock` in `git_dir` cannot take a shared lock now, that
/// is a run holds it. It opens the file for reading only and creates nothing.
fn run_lock_held(git_dir: &Path) -> bool {
    let path = git_dir.join("orq").join("run.lock");
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_file() => {}
        _ => return false,
    }
    let Ok(file) = File::open(&path) else {
        return false;
    };
    if !file.metadata().is_ok_and(|meta| meta.file_type().is_file()) {
        return false;
    }
    match file.try_lock_shared() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}

/// The detail of an item id that cannot name a folder under `orq/items` (item 018), or `None`.
fn bad_item_id(item: &str) -> Option<String> {
    let bad = item.is_empty()
        || item == "."
        || item == ".."
        || item
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control());
    bad.then(|| {
        let shown: String = item.chars().filter(|c| !c.is_control()).collect();
        format!("item id {shown} cannot name a folder")
    })
}

/// Item 018: a pack failure of this adapter.
fn pack_error(detail: String) -> ToolError {
    ToolError::Failed {
        what: "pack".into(),
        detail,
    }
}

impl shipmaster_core::PackStore for JournalFiles {
    /// Writes the pack to a part file beside its name, then renames it over the name, so a
    /// signal never leaves a partial `<version>.txt` (item 018). Nothing goes to `TMPDIR`.
    fn keep(
        &self,
        common_dir: &Path,
        item: &str,
        pack: &shipmaster_core::Pack,
    ) -> Result<PathBuf, ToolError> {
        self.store_gate("pack")?;
        if let Some(detail) = bad_item_id(item) {
            return Err(pack_error(detail));
        }
        let version = pack.version();
        let path = common_dir
            .join("orq/items")
            .join(item)
            .join("packs")
            .join(format!("{version}.txt"));
        let prefix = format!("cannot write {}", path.display());
        let failed = |e: std::io::Error| pack_error(format!("{prefix}: {e}"));
        let folder = links::folders(common_dir, &format!("orq/items/{item}/packs"))
            .map_err(|e| pack_error(e.detail(&prefix)))?;
        let part = folder.join(format!(".{version}.txt.{}.part", std::process::id()));
        let written = (|| {
            // A part file left by an earlier signal is replaced, never followed.
            if fs::symlink_metadata(&part).is_ok() {
                fs::remove_file(&part)?;
            }
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)?;
            file.write_all(pack.text().as_bytes())?;
            file.sync_all()?;
            fs::rename(&part, &path)
        })();
        if let Err(e) = written {
            if fs::symlink_metadata(&part).is_ok() {
                let _ = fs::remove_file(&part);
            }
            return Err(failed(e));
        }
        Ok(path)
    }
}

/// Item 019: the journal read without writing. It opens the file for reading only, takes no
/// lock and changes none of the instance's state.
impl shipmaster_core::JournalReader for JournalFiles {
    fn read(&self, common_dir: &Path) -> Result<Option<JournalRead>, ToolError> {
        let path = common_dir.join("orq").join("journal.jsonl");
        let shown = path.display().to_string();
        let cannot_read = |e: std::io::Error| journal_error(format!("cannot read {shown}: {e}"));
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(cannot_read(e)),
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(cannot_read)?;
        let parsed = parse_bytes(&bytes, &shown)?;
        Ok(Some(
            JournalRead::new(&shown, parsed.rows, parsed.skipped)
                .with_merges(parsed.merges)
                .with_closures(parsed.closures),
        ))
    }
}

/// The flags of the lock files' opens: a symlink at the last name is refused (item 091).
const NO_FOLLOW: OpenFlags = OpenFlags {
    private: false,
    no_follow: true,
    non_blocking: false,
};

/// Item 101: [`NO_FOLLOW`] with an open that never waits, on a FIFO for example.
const NO_FOLLOW_NO_WAIT: OpenFlags = OpenFlags {
    non_blocking: true,
    ..NO_FOLLOW
};

mod slots;
pub use slots::SlotFiles;

mod item_locks;
pub use item_locks::ItemLockFiles;
/// Item 028: the run lock read without taking it. It opens the file read-only, creates
/// nothing, and tries a shared lock once, only on a non-empty text, dropping it at once.
impl shipmaster_core::RunLockProbe for JournalFiles {
    fn probe_run_lock(&self, git_dir: &Path) -> Result<Option<RunHolder>, ToolError> {
        let path = git_dir.join("orq").join("run.lock");
        let shown = path.display().to_string();
        let cannot_read = |e: std::io::Error| lock_error(format!("cannot read {shown}: {e}"));
        let not_regular = || lock_error(format!("cannot read {shown}: not a regular file"));
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(cannot_read(e)),
        }
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(cannot_read(e)),
        };
        match file.metadata() {
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) => return Err(cannot_read(e)),
        }
        let mut text = Vec::new();
        (&file)
            .take(4097)
            .read_to_end(&mut text)
            .map_err(cannot_read)?;
        if text.is_empty() {
            return Ok(None);
        }
        match file.try_lock_shared() {
            Ok(()) => {
                let _ = file.unlock();
                Ok(None)
            }
            Err(TryLockError::WouldBlock) => Ok(Some(holder(&path, &text))),
            Err(TryLockError::Error(e)) => Err(cannot_read(e)),
        }
    }
}

mod queue_lock;
pub use queue_lock::{QueueEditGuard, QueueEditLock, QueueHolder, QueueLockFile};
mod answers;
pub use answers::AnswerFiles;

impl JournalFiles {
    /// Item 035: the clock `acquire` sleeps on between its tries; `new` sleeps the thread.
    pub fn with_clock(
        self,
        clock: std::sync::Arc<dyn shipmaster_core::Clock + Send + Sync>,
    ) -> JournalFiles {
        JournalFiles { clock, ..self }
    }
}

impl shipmaster_core::WrongTestStore for JournalFiles {
    /// Item 037: moves the report into the item folder (a rename, else a copy then a
    /// removal), replacing a file there.
    fn keep_report(
        &self,
        root: &Path,
        common_dir: &Path,
        item: &str,
        attempt: u32,
    ) -> Result<PathBuf, ToolError> {
        self.store_gate(shipmaster_core::WRONG_TEST_FILE)?;
        let failed = |detail: String| ToolError::Failed {
            what: shipmaster_core::WRONG_TEST_FILE.into(),
            detail,
        };
        if let Some(detail) = bad_item_id(item) {
            return Err(failed(detail));
        }
        let source = root.join(shipmaster_core::WRONG_TEST_FILE);
        let name = format!("green-{attempt}.json");
        let path = common_dir
            .join("orq/items")
            .join(item)
            .join("wrong-test")
            .join(&name);
        let prefix = format!("cannot move it to {}", path.display());
        let folder = links::folders(common_dir, &format!("orq/items/{item}/wrong-test"))
            .map_err(|e| failed(e.detail(&prefix)))?;
        let renamed = match fs::rename(&source, &path) {
            Ok(()) => return Ok(path),
            Err(renamed) => renamed,
        };
        if fs::symlink_metadata(&source).is_err() {
            return Err(failed(format!("{prefix}: {renamed}")));
        }
        // Item 068: the copy goes to a new part file renamed over the name, so a link at the
        // name is replaced and never followed; the report is opened without following one.
        let part = folder.join(format!(".{name}.{}.part", std::process::id()));
        let copied = (|| -> Result<(), links::Refused> {
            let mut from = links::open(
                OpenOptions::new().read(true),
                root,
                shipmaster_core::WRONG_TEST_FILE,
                OpenFlags::default(),
            )?;
            // A part file left by an earlier signal is replaced, never followed.
            if fs::symlink_metadata(&part).is_ok() {
                fs::remove_file(&part)?;
            }
            let mut to = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)?;
            std::io::copy(&mut from, &mut to)?;
            to.sync_all()?;
            fs::rename(&part, &path)?;
            fs::remove_file(&source)?;
            Ok(())
        })();
        if let Err(e) = copied {
            if fs::symlink_metadata(&part).is_ok() {
                let _ = fs::remove_file(&part);
            }
            return Err(failed(e.detail(&prefix)));
        }
        Ok(path)
    }
    /// Item 038: the kept report of that attempt, when its path exists (a symbolic link
    /// counts); nothing is written.
    fn kept_report(
        &self,
        common_dir: &Path,
        item: &str,
        attempt: u32,
    ) -> Result<Option<PathBuf>, ToolError> {
        let failed = |detail: String| ToolError::Failed {
            what: shipmaster_core::WRONG_TEST_FILE.into(),
            detail,
        };
        if let Some(detail) = bad_item_id(item) {
            return Err(failed(detail));
        }
        let path = common_dir
            .join("orq/items")
            .join(item)
            .join("wrong-test")
            .join(format!("green-{attempt}.json"));
        match fs::symlink_metadata(&path) {
            Ok(_) => Ok(Some(path)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(failed(format!("cannot read {}: {e}", path.display()))),
        }
    }
}

impl shipmaster_core::ReadingsStore for JournalFiles {
    /// Item 050: writes a part file beside the name, then renames it over the name, as the
    /// pack store does (item 018); a rename replaces a symlink there, never writes through it.
    fn keep_readings(
        &self,
        common_dir: &Path,
        item: &str,
        attempt: u32,
        text: &str,
    ) -> Result<PathBuf, ToolError> {
        self.store_gate(shipmaster_core::READINGS_FILE)?;
        let failed = |detail: String| ToolError::Failed {
            what: shipmaster_core::READINGS_FILE.into(),
            detail,
        };
        if let Some(detail) = bad_item_id(item) {
            return Err(failed(detail));
        }
        let name = format!("readings-{attempt}.md");
        let path = common_dir
            .join("orq/items")
            .join(item)
            .join("draft")
            .join(&name);
        let prefix = format!("cannot write {}", path.display());
        let cannot = |e: std::io::Error| failed(format!("{prefix}: {e}"));
        let folder = links::folders(common_dir, &format!("orq/items/{item}/draft"))
            .map_err(|e| failed(e.detail(&prefix)))?;
        let part = folder.join(format!(".{name}.{}.part", std::process::id()));
        let written = (|| {
            // A part file left by an earlier signal is replaced, never followed.
            if fs::symlink_metadata(&part).is_ok() {
                fs::remove_file(&part)?;
            }
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&part, &path)
        })();
        if let Err(e) = written {
            if fs::symlink_metadata(&part).is_ok() {
                let _ = fs::remove_file(&part);
            }
            return Err(cannot(e));
        }
        Ok(path)
    }
}

/// Item 134: a `closed` row's six keys.
fn closed_json(row: &ClosedRow) -> Value {
    json!({
        "v": VERSION,
        "kind": "closed",
        "item": row.item(),
        "at": row.at().to_string(),
        "by": row.by(),
        "evidence": {"source": row.source().name(), "ref": row.reference()},
    })
}

/// Item 134: the writer of `shipmaster close`. It never creates the journal or its folder,
/// refuses a link at either, and refuses a journal with a line it cannot read or whose last
/// line has no line break. It reads the journal again, then decides every row before it
/// writes the first one.
impl shipmaster_core::ClosedRows for JournalFiles {
    fn append_closed(
        &self,
        common_dir: &Path,
        rows: &[(ClosedRow, usize)],
    ) -> Result<shipmaster_core::ClosedAppend, ToolError> {
        let path = common_dir.join("orq").join("journal.jsonl");
        let shown = path.display().to_string();
        let folder = common_dir.join("orq");
        match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(append_error(format!(
                    "cannot open {shown}: orq is a symlink"
                )));
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(append_error(format!(
                    "cannot open {shown}: {} is not a folder",
                    folder.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(append_error(format!(
                    "the journal {shown} does not exist, and shipmaster close never creates it"
                )));
            }
            Err(e) => {
                return Err(append_error(format!(
                    "cannot read {}: {e}",
                    folder.display()
                )));
            }
        }
        let mut file = links::open(
            OpenOptions::new().read(true).append(true),
            common_dir,
            "orq/journal.jsonl",
            OpenFlags::default(),
        )
        .map_err(|e| match e {
            links::Refused::Io(e) if e.kind() == ErrorKind::NotFound => append_error(format!(
                "the journal {shown} does not exist, and shipmaster close never creates it"
            )),
            other => append_error(other.detail(&format!("cannot open {shown}"))),
        })?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|e| append_error(format!("cannot read {shown}: {e}")))?;
        if bytes.last().is_some_and(|last| *last != b'\n') {
            return Err(append_error(format!(
                "the last line of {shown} has no line break at its end"
            )));
        }
        let parsed = parse_bytes(&bytes, &shown)?;
        if !parsed.skipped.is_empty() {
            let lines: Vec<String> = parsed.skipped.iter().map(u64::to_string).collect();
            return Err(append_error(format!(
                "{shown} has lines shipmaster cannot read: {}",
                lines.join(", ")
            )));
        }
        let read = JournalRead::new(&shown, parsed.rows, Vec::new())
            .with_merges(parsed.merges)
            .with_closures(parsed.closures);
        let mut answers = Vec::with_capacity(rows.len());
        let mut changed: Vec<String> = Vec::new();
        let mut taken: HashSet<&str> = HashSet::new();
        for (row, count) in rows {
            let item = row.item();
            if read.delivered(item).is_some() || !taken.insert(item) {
                answers.push(false);
                continue;
            }
            let now = read
                .rows()
                .iter()
                .filter(|r| r.key().item() == item && r.key().phase() != Phase::Draft)
                .count();
            if now != *count && !changed.iter().any(|known| known == item) {
                changed.push(item.to_owned());
            }
            answers.push(true);
        }
        if !changed.is_empty() {
            return Ok(shipmaster_core::ClosedAppend::Changed(changed));
        }
        let opened = Opened { file, shown };
        for ((row, _), write) in rows.iter().zip(&answers) {
            if *write {
                write_line(&opened, &closed_json(row))??;
            }
        }
        Ok(shipmaster_core::ClosedAppend::Written(answers))
    }
}

mod project_queue_lock;
pub use project_queue_lock::*;

/// Item 164: RED interface stub.
pub fn imported_queue(_file: &Path) -> Option<shipmaster_core::ImportedQueue> {
    None
}
