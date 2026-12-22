//! Item 012: `orq run` with the run lock per checkout and the attempt journal, beside
//! `run_item` (item 010's Limits: "The journal item adds its own ports and its own entry
//! point beside `run_item`").

use super::item::item_lane;
use super::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

// Item 013: `run_resumable`, which resumes an item on its checked-out branch.
mod resumable;
pub use resumable::*;

/// The ports `run_journaled` uses: `run_item`'s and the four journal ports. Never grows.
pub struct JournalPorts<'a> {
    pr: &'a PrPorts<'a>,
    dirs: &'a dyn VcsDirs,
    journal: &'a dyn Journal,
    lock: &'a dyn RunLock,
    wall: &'a dyn WallClock,
}
impl<'a> JournalPorts<'a> {
    pub fn new(
        pr: &'a PrPorts<'a>,
        dirs: &'a dyn VcsDirs,
        journal: &'a dyn Journal,
        lock: &'a dyn RunLock,
        wall: &'a dyn WallClock,
    ) -> JournalPorts<'a> {
        Self {
            pr,
            dirs,
            journal,
            lock,
            wall,
        }
    }
}

/// `orq run` without `--dry-run`: `run_item` with the run lock and the attempt journal, in the
/// order under Behavior. `timeout` applies to each session; `poll` is the sleep between two
/// reads of the merge wait. `progress` gets each line, without a newline, as it happens.
pub fn run_journaled(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &JournalPorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<ItemRun, Refusal> {
    let progress = &mut |event: &RunEvent| progress(&event.to_string());
    let vcs = ports.pr.green.run.vcs;
    let first = |plan: &Plan, _git_dir: &Path| checkout_in(plan, base, vcs, false);
    locked(project, item, ports, first, |plan, _git_dir| {
        journaled(plan, base, timeout, poll, ports, progress)
    })
}

/// Steps 1 to 3 and 8: `dry_run`, the git dir and the run lock, then `body` with the plan and
/// the git dir while the lock is held; every return of `body` releases the lock, as the last
/// port call. Item 156: when the lock port knows that no run holds the lock, `first` runs
/// the checkout's reads once before the lock, so their refusal writes nothing.
fn locked<T, C>(
    project: &str,
    item: &str,
    ports: &JournalPorts<'_>,
    first: impl FnOnce(&Plan, &Path) -> Result<C, Refusal>,
    body: impl FnOnce(Plan, &Path) -> Result<T, Refusal>,
) -> Result<T, Refusal> {
    let run = ports.pr.green.run;
    // 1. Every check of the dry run, once; no journal port before it.
    let plan = dry_run(project, item, run.shipcraft, run.items)?;
    let before = Stage::BeforeBranch;

    // 2. The checkout's git dir.
    let git_dir = ports.dirs.git_dir().map_err(|e| before.tool(e))?;

    // Item 156: the checkout's first reads, before any write, when no run holds the lock. A
    // run that took the lock while they ran may have changed the checkout under them: then
    // their refusal is dropped and the lock below names that run.
    if ports.lock.free(&git_dir)
        && let Err(refusal) = first(&plan, &git_dir)
        && ports.lock.free(&git_dir)
    {
        return Err(refusal);
    }

    // 3. The run lock.
    let id = plan.item().id().to_owned();
    let since = ports.wall.now();
    match ports.lock.acquire(&git_dir, &id, since) {
        Ok(None) => {}
        Ok(Some(holder)) => return Err(held(&holder)),
        Err(ToolError::Failed { detail, .. }) => {
            return Err(Refusal::new(
                "shipmaster",
                "the run lock cannot be taken",
                &detail,
                "fix what the Why line says (shipmaster keeps its run lock in the checkout's git dir), then run shipmaster run again",
            ));
        }
        Err(error) => return Err(before.tool(error)),
    }

    // 4 to 7. Every return from here releases the lock, as the last port call (8).
    let result = body(plan, &git_dir);
    ports.lock.release();
    result
}

/// Step 3's refusal when another run holds the lock.
fn held(holder: &RunHolder) -> Refusal {
    let path = holder.path();
    match (holder.pid(), holder.item(), holder.since()) {
        (Some(pid), Some(item), Some(since)) => Refusal::new(
            "shipmaster",
            &format!(
                "another shipmaster run holds this checkout (pid {pid}, item {item}, since {since})"
            ),
            &format!("one shipmaster run per checkout or worktree; it holds the run lock {path}"),
            &format!(
                "wait for that run to end, or stop it with kill -INT {pid} (it stops its session and records the attempt as interrupted), then run shipmaster run again; if it refuses because the item's branch exists, follow its Next line"
            ),
        ),
        _ => Refusal::new(
            "shipmaster",
            "another shipmaster run holds this checkout",
            &format!(
                "one shipmaster run per checkout or worktree; it holds the run lock {path}, whose holder is not written yet"
            ),
            "wait for that run to end, then run shipmaster run again",
        ),
    }
}

/// Steps 4 to 7, with the lock held: the journal, then the lane with its rows.
fn journaled(
    plan: Plan,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &JournalPorts<'_>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<ItemRun, Refusal> {
    let (read, _) = open_journal(ports, progress)?;
    let id = plan.item().id().to_owned();
    let mut rows = JournalRows::new(ports, &id, read.rows());
    let begin = Begin::fresh(plan);
    let result = item_lane(begin, base, timeout, poll, ports.pr, &mut rows, progress);
    if result.is_err() {
        // 6. A refused phase's attempt ends after every progress line of that phase.
        rows.close(progress);
    }
    result
}

/// Step 4: the git common dir, the journal and its skipped-line notices. Also gives the common
/// dir it read, for item 015's CI record (no second `VcsDirs` call).
fn open_journal(
    ports: &JournalPorts<'_>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<(JournalRead, PathBuf), Refusal> {
    let before = Stage::BeforeBranch;
    let common = ports.dirs.common_dir().map_err(|e| before.tool(e))?;
    let read = match ports.journal.open(&common) {
        Ok(read) => read,
        Err(ToolError::Failed { detail, .. }) => {
            return Err(Refusal::new(
                "shipmaster",
                "the attempt journal cannot be opened",
                &detail,
                "fix what the Why line says (shipmaster keeps its attempt journal in the repository's git common dir), then run shipmaster run again",
            ));
        }
        Err(error) => return Err(before.tool(error)),
    };
    for n in read.skipped() {
        progress(&RunEvent::Line(format!(
            "shipmaster: journal: skipped line {n} of {}: not a row shipmaster reads",
            safe(read.path())
        )));
    }
    Ok((read, common))
}

/// The attempt a start row opened and no end row closed yet.
struct Open {
    key: AttemptKey,
    end: Option<SessionEnd>,
    /// Item 039: a repair RED's redo commit, once `orq: red repaired` named it; a `refused` or
    /// `failed` end row records it as `red_commit`.
    repaired: Option<Sha>,
}

/// What `run_with_fixes` gives its rows (item 015): the fix hook's ports and settings.
struct FixCtx<'j> {
    ports: &'j FixPorts<'j>,
    plan: Plan,
    root: PathBuf,
    git_dir: PathBuf,
    common_dir: PathBuf,
    timeout: Duration,
    /// Choice 13: the replay runs once per run, and once more after a noted round (item 150).
    replayed: bool,
    /// Item 150: after the note's round, the replay gives the counts with no cap.
    uncapped: bool,
    /// Item 137: the highest attempt read of each Actions run, for the whole process.
    runs: HashMap<u64, u32>,
}

/// `Rows` that append the attempt journal's rows (item 012 choices 8, 9, 15 and 17).
struct JournalRows<'j> {
    journal: &'j dyn Journal,
    wall: &'j dyn WallClock,
    item: String,
    /// The highest attempt of each phase of this item, read or appended (choice 15).
    highest: HashMap<Phase, u32>,
    open: Option<Open>,
    /// The git dir every session request carries; only `run_resumable` sets it.
    session_dir: Option<PathBuf>,
    /// Every row read, written at step 7 or appended by this run, in file order (item 015).
    history: Vec<JournalRow>,
    /// The fix hook; only `run_with_fixes` sets it.
    fix: Option<FixCtx<'j>>,
    /// Item 018: the version and guides of the pack kept for the next start row.
    pending: Option<(String, Vec<(String, String)>)>,
    /// Item 050: the draft's attempt, started and not ended yet; kept apart from `open`.
    draft: Option<AttemptKey>,
    /// Item 145: the answer the next start row takes; read once, before any row is written.
    carry: Option<PendingAnswer>,
    /// Item 145: the note block, its size and the phase of the start row that took it, for
    /// that row's session; item 146: also a verdict's line and decision block.
    input: Option<Noted>,
    /// Item 146: the decision block the GREEN that carries `test_right` gets.
    decision: Option<String>,
    /// Item 147: the line of answers that cannot be read was said in this run.
    unread: bool,
}

/// Item 145: what the session of the start row that took the answer gets, and its line.
struct Noted {
    choice: PendingChoice,
    phase: Phase,
    /// The input: the decision block, the note block, or both.
    text: Option<String>,
    /// The size of the note's text in bytes.
    bytes: Option<usize>,
}
impl<'j> JournalRows<'j> {
    fn new(ports: &JournalPorts<'j>, item: &str, read: &[JournalRow]) -> Self {
        let mut highest: HashMap<Phase, u32> = HashMap::new();
        for row in read {
            let key = row.key();
            if key.item() == item {
                let n = highest.entry(key.phase()).or_default();
                *n = (*n).max(key.attempt());
            }
        }
        Self {
            journal: ports.journal,
            wall: ports.wall,
            item: item.to_owned(),
            highest,
            open: None,
            session_dir: None,
            history: read.to_vec(),
            fix: None,
            pending: None,
            draft: None,
            carry: None,
            input: None,
            decision: None,
            unread: false,
        }
    }

    /// Appends `row`, and keeps it in the history once written.
    fn append(&mut self, row: JournalRow) -> Result<(), ToolError> {
        self.journal.append(&row)?;
        self.history.push(row);
        Ok(())
    }

    /// A start row right before a session; `fix`: a fix attempt's reason and judged head.
    fn begin(
        &mut self,
        phase: Phase,
        role: &Role,
        red: Option<(&str, Option<Sha>)>,
        fix: Option<(FixReason, Sha)>,
    ) -> Result<(), ToolError> {
        self.begin_row(phase, role, red, fix, None)
    }

    /// `begin`, with item 037's repair key: `Some(stash)` on a repair RED's start row.
    fn begin_row(
        &mut self,
        phase: Phase,
        role: &Role,
        red: Option<(&str, Option<Sha>)>,
        fix: Option<(FixReason, Sha)>,
        repair: Option<Option<Sha>>,
    ) -> Result<(), ToolError> {
        let n = self.highest.get(&phase).copied().unwrap_or(0) + 1;
        let key = AttemptKey::new(&self.item, phase, n);
        let pending = self.pending.take();
        let version = pending
            .as_ref()
            .map_or("none", |(version, _)| version.as_str());
        let mut row = AttemptStart::new(key.clone(), role, self.wall.now(), version);
        if let Some((_, guides)) = &pending {
            let guides: Vec<(&str, &str)> = guides
                .iter()
                .map(|(path, version)| (path.as_str(), version.as_str()))
                .collect();
            row = row.with_guides(&guides);
        }
        if let Some((lock, commit)) = red {
            row = row.with_lock(lock);
            if let Some(commit) = commit {
                row = row.with_red_commit(commit);
            }
        }
        if let Some((reason, head)) = fix {
            row = row.with_fix(reason, head);
        }
        if let Some(stash) = repair {
            row = row.with_repair(stash);
        }
        // Item 145 choice 5: the first start row written takes the answer.
        self.input = None;
        let carried = self.carry.take();
        if let Some(answer) = &carried {
            row = row.with_answer(AnswerRef::new(
                answer.at(),
                answer.choice(),
                answer.note().is_some(),
            ));
        }
        self.append(JournalRow::Start(row))?;
        let decision = self.decision.take();
        if let Some(answer) = &carried {
            let choice = answer.choice();
            let note = answer.note();
            // Item 146: the GREEN of a `test_right` gets the decision block, before the note.
            let decision = decision.filter(|_| choice == PendingChoice::TestRight);
            let text = match (decision, note) {
                (Some(decision), Some(note)) => Some(format!("{decision}\n{}", note.block())),
                (Some(decision), None) => Some(decision),
                (None, Some(note)) => Some(note.block()),
                (None, None) => None,
            };
            if text.is_some() || choice.is_verdict() {
                self.input = Some(Noted {
                    choice,
                    phase,
                    text,
                    bytes: note.map(|note| note.text().len()),
                });
            }
        }
        self.highest.insert(phase, n);
        self.open = Some(Open {
            key,
            end: None,
            repaired: None,
        });
        Ok(())
    }

    /// The open attempt's `ok` row; `fix_commit`: HEAD after a good fix.
    fn finish(
        &mut self,
        red: Option<(&str, Option<Sha>)>,
        fix_commit: Option<Sha>,
    ) -> Result<(), ToolError> {
        // Closed whatever the append gives: a failed `ok` row is refused, not retried.
        let Some(Open { key, end, .. }) = self.open.take() else {
            return Ok(());
        };
        let mut row = AttemptEnd::new(key, self.wall.now(), AttemptResult::Ok);
        if let Some(end) = &end {
            row = row.with_session(end);
        }
        if let Some((lock, commit)) = red {
            row = row.with_lock(lock);
            if let Some(commit) = commit {
                row = row.with_red_commit(commit);
            }
        }
        if let Some(commit) = fix_commit {
            row = row.with_fix_commit(commit);
        }
        self.append(JournalRow::End(row))
    }

    /// Item 037: the open GREEN's end row `wrong_test`, with the reported test and the kept
    /// report's path.
    fn end_wrong_test(&mut self, test: &str, report: &str) -> Result<(), ToolError> {
        let Some(Open { key, end, .. }) = self.open.take() else {
            return Ok(());
        };
        let mut row = AttemptEnd::new(key, self.wall.now(), AttemptResult::WrongTest);
        if let Some(end) = &end {
            row = row.with_session(end);
        }
        self.append(JournalRow::End(row.with_wrong_test(test, report)))
    }

    /// Item 145: `request` with the note of the start row written last, once, and its line.
    fn noted(
        &mut self,
        request: SessionRequest,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> SessionRequest {
        let Some(noted) = self.input.take() else {
            return request;
        };
        let with = match noted.bytes {
            Some(bytes) => format!(", with a note of {bytes} bytes"),
            None => String::new(),
        };
        progress(&RunEvent::Line(format!(
            "shipmaster: the answer {} goes to this {} session{with}",
            noted.choice.name(),
            noted.phase.name()
        )));
        match &noted.text {
            Some(text) => request.with_input(text),
            None => request,
        }
    }

    /// Item 150: the answer this run carries has a note no session took yet.
    fn noted_answer(&self) -> bool {
        self.carry
            .as_ref()
            .is_some_and(|answer| answer.note().is_some())
    }

    /// Every session request carries `git_dir` (item 013 choice 8).
    fn with_session_dir(mut self, git_dir: &Path) -> Self {
        self.session_dir = Some(git_dir.to_owned());
        self
    }

    /// Item 018: the session's pack, read through `PackFiles` and kept by `PackStore`, when
    /// `run_with_fixes` has packs; its version and guides wait for the next start row.
    /// `Ok(None)` without packs. `fix`: a fix round's evidence, round and cap.
    fn make_pack(
        &mut self,
        kind: PackKind,
        spec: &ItemSpec,
        path: &str,
        red: Option<(&str, Option<Sha>)>,
        fix: Option<(&FixEvidence, u8, u8)>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<String>, Refusal> {
        let extra = match fix {
            Some((evidence, round, cap)) => PackExtra::Fix(evidence, round, cap),
            None => PackExtra::None,
        };
        match self.built_pack(kind, spec, path, red, extra, progress) {
            Ok(built) => Ok(built),
            Err(PackStop::Port(e)) => Err(port_refusal(e, PACK_NEXT)),
            Err(PackStop::Size { what, why }) => {
                Err(Refusal::new("shipmaster", &what, &why, PACK_SIZE_NEXT))
            }
        }
    }

    /// `make_pack`'s steps, with each stop kept apart so a repair can word its own Next.
    /// With the repair ports, a GREEN pack also says how to report a wrong test (item 038).
    fn built_pack(
        &mut self,
        kind: PackKind,
        spec: &ItemSpec,
        path: &str,
        red: Option<(&str, Option<Sha>)>,
        extra: PackExtra<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<String>, PackStop> {
        let Some(ctx) = &self.fix else {
            return Ok(None);
        };
        let Some((files, store)) = ctx.ports.packs else {
            return Ok(None);
        };
        let repairs = ctx.ports.repairs.is_some();
        let common_dir = ctx.common_dir.clone();
        let refuse = PackStop::Port;

        // 2. The files, then the names.
        let rules = files.text("AGENTS.md").map_err(refuse)?;
        let blueprint = files.text("architecture/blueprint.toml").map_err(refuse)?;
        let brief_path = match (kind, spec.lane()) {
            (PackKind::Red, _) => Some(".shipcraft/briefs/red.md"),
            (PackKind::Green, _) | (PackKind::Fix, Lane::Behavior) => {
                Some(".shipcraft/briefs/green.md")
            }
            _ => None,
        };
        let brief = match brief_path {
            Some(brief_path) => files.text(brief_path).map_err(refuse)?,
            None => None,
        };
        let names = files.env_names().map_err(refuse)?;

        // 3. The pack.
        let mut pack = Pack::new(kind, spec, path);
        if let Some(text) = &rules {
            pack = pack.with_rules(text);
        }
        if let Some(text) = &blueprint {
            pack = pack.with_blueprint(text);
        }
        if let Some(text) = &brief {
            pack = pack.with_brief(text);
        }
        if let Some((lock, commit)) = red {
            pack = pack.with_red(lock, commit);
        }
        if repairs {
            pack = pack.with_wrong_test_report();
        }
        match extra {
            PackExtra::None => {}
            PackExtra::Fix(evidence, round, cap) => pack = pack.with_fix(evidence, round, cap),
            PackExtra::Repair {
                report,
                lock,
                commit,
            } => pack = pack.with_green_report(report).with_repair(lock, commit),
        }
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let pack = pack.with_env_names(&names);

        // 4. What cannot pass as an argument.
        let text = pack.text();
        let name = kind.name();
        if text.len() > PACK_MAX_BYTES {
            return Err(PackStop::Size {
                what: format!("the context pack for {name} is too large to pass as an argument"),
                why: format!(
                    "it is {} bytes, over {PACK_MAX_BYTES}; the prompt is the agent's last argument",
                    text.len()
                ),
            });
        }
        if text.contains('\0') {
            return Err(PackStop::Size {
                what: format!("the context pack for {name} holds a NUL byte"),
                why: "a NUL byte cannot pass in an argument; it came from AGENTS.md, the blueprint, the brief or the item's frozen interface".to_owned(),
            });
        }

        // 5 and 6. Kept, then shown.
        let kept = store.keep(&common_dir, &self.item, &pack).map_err(refuse)?;
        let version = pack.version();
        progress(&RunEvent::Line(format!(
            "shipmaster: pack {version} for {name}: {}",
            safe(&kept.display().to_string())
        )));
        let guides = pack
            .guides()
            .into_iter()
            .map(|(path, version)| (path, version.as_str().to_owned()))
            .collect();
        self.pending = Some((version.as_str().to_owned(), guides));
        Ok(Some(text))
    }

    /// Step 6: the open attempt's end row after a refusal, `failed` or `refused` (choice 9).
    /// A row that cannot be appended gets a notice; the phase's refusal stands. `false`: the
    /// row was not written (item 147).
    fn close(&mut self, progress: &mut dyn FnMut(&RunEvent)) -> bool {
        let Some(Open { key, end, repaired }) = self.open.take() else {
            return true;
        };
        let result = match &end {
            Some(end) if !end.timed_out() && end.exit_code() == Some(0) => AttemptResult::Refused,
            _ => AttemptResult::Failed,
        };
        let row = AttemptEnd::new(key.clone(), self.wall.now(), result);
        let row = match &end {
            Some(end) => row.with_session(end),
            None => row,
        };
        let row = match repaired {
            Some(commit) => row.with_red_commit(commit),
            None => row,
        };
        if let Err(error) = self.append(JournalRow::End(row)) {
            let detail = match error {
                ToolError::Failed { detail, .. }
                | ToolError::TimedOut { detail, .. }
                | ToolError::Cancelled { detail, .. } => detail,
                ToolError::Refused(refusal) => {
                    refusal.text().lines().next().unwrap_or_default().to_owned()
                }
                ToolError::Missing { program } => {
                    format!("{program} is not installed or not on PATH")
                }
            };
            progress(&RunEvent::Line(format!(
                "shipmaster: journal: the end row of {} attempt {} of item {} was not written: {}",
                key.phase().name(),
                key.attempt(),
                key.item(),
                safe(&detail)
            )));
            return false;
        }
        true
    }
}
impl Rows for JournalRows<'_> {
    fn start(
        &mut self,
        phase: Phase,
        role: &Role,
        red: Option<(&str, Option<Sha>)>,
    ) -> Result<(), ToolError> {
        self.begin(phase, role, red, None)
    }

    fn noted(
        &mut self,
        request: SessionRequest,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> SessionRequest {
        JournalRows::noted(self, request, progress)
    }

    fn session(&mut self, end: &SessionEnd) {
        if let Some(open) = &mut self.open {
            open.end = Some(end.clone());
        }
    }

    fn ok(&mut self, red: Option<(&str, Option<Sha>)>) -> Result<(), ToolError> {
        self.finish(red, None)
    }

    fn session_dir(&self) -> Option<&Path> {
        self.session_dir.as_deref()
    }

    fn fixes(&mut self) -> Option<&mut dyn Fixes> {
        if self.fix.is_some() { Some(self) } else { None }
    }

    fn repairs(&mut self) -> Option<&mut dyn Repairs> {
        let on = self
            .fix
            .as_ref()
            .is_some_and(|fix| fix.ports.repairs.is_some());
        if on { Some(self) } else { None }
    }

    fn caps(&self) -> Caps {
        self.fix.as_ref().map_or(CAPS, |fix| fix.ports.caps)
    }

    fn merge_wait(&self) -> Option<(u32, &dyn WallClock)> {
        let minutes = self.fix.as_ref()?.ports.merge_wait?;
        Some((minutes, self.wall))
    }

    fn notifier(&self) -> Option<&dyn Notifier> {
        self.fix.as_ref()?.ports.notifier
    }

    fn pack(
        &mut self,
        kind: PackKind,
        spec: &ItemSpec,
        path: &str,
        red: Option<(&str, Option<Sha>)>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<String>, Refusal> {
        self.make_pack(kind, spec, path, red, None, progress)
    }

    fn draft_start(&mut self, role: &Role) -> Result<(), ToolError> {
        if self
            .fix
            .as_ref()
            .and_then(|fix| fix.ports.draft_rows)
            .is_none()
        {
            return Ok(());
        }
        let n = self.highest.get(&Phase::Draft).copied().unwrap_or(0) + 1;
        let key = AttemptKey::new(&self.item, Phase::Draft, n);
        let row = AttemptStart::new(key.clone(), role, self.wall.now(), "none");
        self.append(JournalRow::Start(row))?;
        self.highest.insert(Phase::Draft, n);
        self.draft = Some(key);
        Ok(())
    }

    fn draft_end(&mut self, end: DraftEnd, progress: &mut dyn FnMut(&RunEvent)) {
        let Some(key) = self.draft.take() else {
            return;
        };
        let DraftEnd {
            result,
            session,
            mut join,
            readings,
        } = end;
        let store = self.fix.as_ref().and_then(|fix| {
            fix.ports
                .draft_rows
                .map(|store| (store, fix.common_dir.clone()))
        });
        if let (Some(text), Some((store, common_dir))) = (readings, store) {
            match store.keep_readings(&common_dir, &self.item, key.attempt(), &text) {
                Ok(path) => join = join.with_readings(&path.to_string_lossy()),
                Err(e) => progress(&RunEvent::Line(format!(
                    "shipmaster: draft: readings not kept: {}",
                    error_detail(&e)
                ))),
            }
        }
        let mut row = AttemptEnd::new(key, self.wall.now(), result);
        if let Some(session) = &session {
            row = row.with_session(session);
        }
        if let Err(e) = self.append(JournalRow::End(row.with_join(join))) {
            progress(&RunEvent::Line(format!(
                "shipmaster: draft: no end row: {}",
                error_detail(&e)
            )));
        }
    }
}

/// What a pack adds for its session: a fix round, or a repair RED's report and lines.
enum PackExtra<'a> {
    None,
    Fix(&'a FixEvidence, u8, u8),
    /// Item 038: the GREEN's report (`Test: <test>` then the reason), the lock and the RED
    /// commit.
    Repair {
        report: &'a str,
        lock: &'a str,
        commit: Option<Sha>,
    },
}

/// Why a pack stopped: a port error, or item 018's size or NUL check (What and Why).
enum PackStop {
    Port(ToolError),
    Size { what: String, why: String },
}

/// Item 018: the Next line of a pack that could not be read or kept.
const PACK_NEXT: &str = "run the same shipmaster run command again without --pack: no session started, and shipmaster goes on with the item; if the Why line names a file that git tracks, change it on the base branch for a later item, because a change on the item's branch stops shipmaster from resuming it";
/// Item 018: the Next line of a pack too large or holding a NUL byte.
const PACK_SIZE_NEXT: &str = "run the same shipmaster run command again without --pack: no session started, and shipmaster goes on with the item; shorten AGENTS.md, the blueprint, the brief or the frozen interface on the base branch before you use --pack for a later item";
