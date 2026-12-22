//! Item 013: `orq run` resumes an item from the facts and the journal, beside
//! `run_journaled` (choice 2: `run_journaled` keeps its port calls and its rows).

use super::super::item::{PrAt, Resumed, item_lane};
use super::*;

// Item 015: `run_with_fixes`, its fix hook and the replay.
mod fixes;
pub use fixes::*;

// Item 037: the wrong-test repair and its resume guard.
mod repairs;

/// The ports `run_resumable` uses: `run_journaled`'s and the session probe. Never grows.
pub struct ResumePorts<'a> {
    journal: &'a JournalPorts<'a>,
    probe: &'a dyn SessionProbe,
}
impl<'a> ResumePorts<'a> {
    pub fn new(journal: &'a JournalPorts<'a>, probe: &'a dyn SessionProbe) -> ResumePorts<'a> {
        Self { journal, probe }
    }
}

/// `orq run` without `--dry-run`: `run_journaled`, or the item resumed on its checked-out
/// branch, in the order under Behavior. `timeout` applies to each session; `poll` is the
/// sleep between two reads of the merge wait. `progress` gets each line, without a newline.
pub fn run_resumable(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &ResumePorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<ItemRun, Refusal> {
    let progress = &mut |event: &RunEvent| progress(&event.to_string());
    let settings = Resumed {
        ports: ports.journal.pr,
        base,
        timeout,
        poll,
    };
    let first = |plan: &Plan, git_dir: &Path| first_reads(plan, git_dir, base, ports);
    locked(project, item, ports.journal, first, |plan, git_dir| {
        resumable(plan, git_dir, &settings, ports, None, progress)
    })
}

/// Item 156: the reads of steps 5 and 6 run once before the run lock. A live session is named
/// first; a probe that fails is passed over, since it runs again under the lock.
fn first_reads(
    plan: &Plan,
    git_dir: &Path,
    base: &str,
    ports: &ResumePorts<'_>,
) -> Result<Checked, Refusal> {
    if let Ok(Some(live)) = ports.probe.running(git_dir) {
        return Err(live_refusal(&live));
    }
    checkout_in(plan, base, ports.journal.pr.green.run.vcs, true)
}

/// Steps 4 to 7 and the resume path, with the run lock held. `fix`: `run_with_fixes`'s ports,
/// which give the rows their fix hook (item 015).
fn resumable(
    plan: Plan,
    git_dir: &Path,
    settings: &Resumed<'_>,
    ports: &ResumePorts<'_>,
    fix: Option<&FixPorts<'_>>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<ItemRun, Refusal> {
    let journal = ports.journal;
    let before = Stage::BeforeBranch;

    // 4. The journal and its skipped-line notices.
    let (read, common_dir) = open_journal(journal, progress)?;

    // Item 145: the answer this run carries, from the rows read before it writes any.
    let mut unread = false;
    let carry = fix.and_then(|fix| {
        carried_answer(
            fix,
            journal,
            plan.item().id(),
            read.rows(),
            &mut unread,
            progress,
        )
    });

    // 5. The session probe, before anything is written (choice 8).
    match ports.probe.running(git_dir) {
        Ok(None) => {}
        Ok(Some(live)) => return Err(live_refusal(&live)),
        Err(error) => return Err(before.tool(error)),
    }

    // 6. The checkout: item 006's steps, or the item's own branch checked out.
    let vcs = journal.pr.green.run.vcs;
    let checked = checkout_in(&plan, settings.base, vcs, true)?;

    // 7. Open attempts, once this checkout owns the item (choice 3).
    let id = plan.item().id().to_owned();
    let mut seen = read.rows().to_vec();
    for start in open_attempts(read.rows(), &id) {
        let at = journal.wall.now();
        let row = JournalRow::End(AttemptEnd::interrupted(&start, at));
        journal.journal.append(&row).map_err(|e| before.tool(e))?;
        seen.push(row);
        let key = start.key();
        progress(&RunEvent::Line(format!(
            "shipmaster: journal: {} attempt {} of item {id} was left open; recorded as interrupted",
            key.phase().name(),
            key.attempt()
        )));
    }

    let mut rows = JournalRows::new(journal, &id, &seen).with_session_dir(git_dir);
    rows.carry = carry;
    rows.unread = unread;
    if let Some(fix) = fix {
        let (Checked::Fresh(checkout) | Checked::Resume(checkout)) = &checked;
        rows.fix = Some(FixCtx {
            ports: fix,
            plan: plan.clone(),
            root: checkout.root.clone(),
            git_dir: git_dir.to_owned(),
            common_dir,
            timeout: settings.timeout,
            replayed: false,
            uncapped: false,
            runs: HashMap::new(),
        });
    }
    let result = match checked {
        Checked::Fresh(checkout) => {
            // Item 146: a verdict is not used once the branch is gone.
            repairs::verdict_fresh(&mut rows, &seen, &checkout.branch, progress);
            let begin = Begin {
                plan,
                entry: Entry::Checked(checkout),
            };
            let Resumed {
                ports,
                base,
                timeout,
                poll,
            } = *settings;
            item_lane(begin, base, timeout, poll, ports, &mut rows, progress)
        }
        Checked::Resume(checkout) => resume(plan, checkout, &seen, settings, &mut rows, progress),
    };
    if result.is_err() {
        // A refused phase's attempt ends after every progress line of that phase.
        rows.close(progress);
    }
    // Item 065: the merge, once, before the run lock is released; a failed append is a notice.
    if let Ok(run) = &result
        && let Err(e) = journal.journal.append_merge(run)
    {
        progress(&RunEvent::Line(format!(
            "shipmaster: journal: the merge of item {} is not recorded: {}",
            safe(run.item().id()),
            safe(&crate::status::tool(&e))
        )));
    }
    result
}

/// Item 145: the answer of "Which answer a run carries", read once with the clock; answers
/// that cannot be read give one line, and the run goes on without them.
fn carried_answer(
    fix: &FixPorts<'_>,
    journal: &JournalPorts<'_>,
    item: &str,
    rows: &[JournalRow],
    unread: &mut bool,
    progress: &mut dyn FnMut(&RunEvent),
) -> Option<PendingAnswer> {
    let (store, project) = fix.answers?;
    // Item 147: a `change` goes only to a change round, from the wait.
    let answers = read_answers(store, journal.wall, unread, progress)?
        .into_iter()
        .filter(|a| a.choice() != PendingChoice::Change)
        .collect::<Vec<_>>();
    pending_carried_answer(&answers, project, item, rows).cloned()
}

/// Item 145: the answers dated up to the clock; answers that cannot be read give one line in
/// a run (`unread`: said already), and `None`.
fn read_answers(
    store: &dyn PendingAnswerStore,
    wall: &dyn WallClock,
    unread: &mut bool,
    progress: &mut dyn FnMut(&RunEvent),
) -> Option<Vec<PendingAnswer>> {
    let answers = match store.answers() {
        Ok(answers) => answers,
        Err(e) => {
            if !std::mem::replace(unread, true) {
                progress(&RunEvent::Line(format!(
                    "shipmaster: the answers cannot be read: {}; this run goes on without them",
                    error_detail(&e)
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect::<String>()
                )));
            }
            return None;
        }
    };
    let now = wall.now();
    Some(answers.into_iter().filter(|a| a.at() <= now).collect())
}

/// Step 5's refusal: a session of an earlier run may still run.
fn live_refusal(live: &LiveSession) -> Refusal {
    let (pgid, path) = (live.pgid(), safe(live.path()));
    Refusal::new(
        "shipmaster",
        &format!("a session of an earlier shipmaster run may still run (process group {pgid})"),
        &format!(
            "that run ended without stopping its session (for example kill -9), and the session may still change the checkout; {path} names the group"
        ),
        &format!(
            "check it with pgrep -l -g {pgid}; once it has ended, or after you stop it with kill -TERM -- -{pgid}, run shipmaster run again; if pgrep lists no agent session there (the number was reused), empty {path} first"
        ),
    )
}

/// The resume path, with the item's branch checked out: the facts, the decision, then the
/// phase it names. `seen`: the rows read and the rows that closed open attempts.
fn resume(
    plan: Plan,
    checkout: Checkout,
    seen: &[JournalRow],
    settings: &Resumed<'_>,
    rows: &mut JournalRows<'_>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<ItemRun, Refusal> {
    let green = settings.ports.green;
    let (vcs, base) = (green.run.vcs, settings.base);
    let spec = plan.item();
    let (id, lane) = (spec.id().to_owned(), spec.lane());
    let branch = checkout.branch.clone();
    let after = Stage::AfterBranch {
        base,
        branch: &branch,
    };

    // 1. The facts, in their order (choice 4).
    let dirty = vcs.changed_paths().map_err(|e| after.tool(e))?;
    let committed = vcs.changed_since(base).map_err(|e| after.tool(e))?;
    let status = green.run.shipcraft.status().map_err(|e| after.tool(e))?;
    // Item 146: the facts with the tree's changes left out, for a verdict's step 2.
    let mut clean = BranchFacts::new(lane)
        .with_committed(&strs(&committed))
        .with_open_locks(&strs(status.open_locks()));
    match lane {
        Lane::Behavior => {
            let mut in_head = vec![];
            for path in committed.iter().filter(|p| is_lock_path(p)) {
                if vcs.is_committed(path).map_err(|e| after.tool(e))? {
                    in_head.push(path.as_str());
                }
            }
            let head_changed = green.history.changed_by_head().map_err(|e| after.tool(e))?;
            clean = clean
                .with_in_head(&in_head)
                .with_head_changed(&strs(&head_changed));
        }
        Lane::Mechanical => {
            clean = clean.with_judged(last_attempt_ok(seen, &id, Phase::Green));
        }
    }
    let facts = clean.clone().with_dirty(&strs(&dirty));

    // Item 146: a verdict the run carries, before `resume_at`, the guard and the report checks.
    let judged = repairs::verdict(
        rows,
        seen,
        &checkout,
        &dirty,
        &|| resume_at(&id, base, &branch, &clean),
        green.history,
        &after,
        progress,
    )?;
    if let Some(judged) = judged {
        progress(&RunEvent::Line(format!(
            "shipmaster: item {id}: {}",
            spec.title()
        )));
        progress(&RunEvent::Resuming {
            id: id.to_string(),
            phase: judged.phase().to_string(),
            branch: branch.to_string(),
        });
        let lock = judged.lock().to_owned();
        repairs::judged_steps(rows, judged, &checkout, &after, progress)?;
        let mut tracked = Item::tracked(lane, rows.caps());
        tracked.apply(Fact::Started);
        tracked.apply(Fact::SpecReady);
        tracked.apply(Fact::RedCommitted);
        return settings.green(plan, checkout, &lock, tracked, rows, progress);
    }

    // Item 038 step 0: a report among the branch's changes, before rules (b) and (d2).
    let mut gate = repairs::report_gate(rows, seen, lane);
    repairs::report_before_rules(
        rows,
        &checkout,
        &mut gate,
        (&dirty, &committed, status.open_locks()),
    )?;

    // Item 015 choice 13: a good fix's commit at HEAD resumes at pr without `resume_at`, whose
    // rule (d2) would refuse it. HEAD is read only when such a row exists; a failed read is
    // kept for after `resume_at` (item 034 review round 1).
    let mut after_fix = None;
    let mut head_read = None;
    let mut head_failed = None;
    if rows.fix.is_some()
        && dirty.is_empty()
        && status.open_locks().is_empty()
        && let Some(good) = last_good_fix(seen, &id)
    {
        match green.history.head() {
            Ok(text) if Sha::parse(&text) == Some(good.commit) => {
                after_fix = Some((good.commit, good));
            }
            Ok(text) => head_read = Some(text),
            Err(error) => head_failed = Some(error),
        }
    }

    // 2. The decision; a refusal starts nothing.
    let decision = match &after_fix {
        Some((_, good)) => Decision::At(ResumeAt::Pr {
            lock: match lane {
                Lane::Behavior => good.lock.clone(),
                Lane::Mechanical => None,
            },
        }),
        None => match resume_at(&id, base, &branch, &facts) {
            // Item 034 review round 1: item 015's failed HEAD read goes to Behavior step 4 on
            // rule (d2)'s facts (HEAD is not read again), and is item 015's refusal otherwise.
            decided if let Some(error) = head_failed => {
                return match (decided, after_close_lock(&facts)) {
                    (Err(refusal), Some(_)) => {
                        merge_check_failed(&branch, &tool_why(&error), progress);
                        Err(refusal)
                    }
                    _ => Err(after.tool(error)),
                };
            }
            Ok(at) => Decision::At(at),
            // Item 034: rule (d2) on a PR merged at HEAD ends the item.
            Err(refusal) => match after_close_lock(&facts) {
                None => return Err(refusal),
                Some(lock) => {
                    let ports = settings.ports;
                    match merged_after_close(ports, &branch, head_read, progress) {
                        Some(done) => Decision::Merged { lock, done },
                        None => return Err(refusal),
                    }
                }
            },
        },
    };

    // Item 037's resume guard: a repair under way refuses before its redo commit, against
    // another lock or after its lock closed; nothing starts and no row is written.
    let guard = match &decision {
        Decision::At(ResumeAt::Green { lock }) => repairs::guard(
            rows,
            seen,
            &checkout,
            Some(lock),
            None,
            green.history,
            &after,
        )?,
        Decision::At(ResumeAt::Pr { lock }) => repairs::guard(
            rows,
            seen,
            &checkout,
            None,
            Some(lock.as_deref()),
            green.history,
            &after,
        )?,
        _ => repairs::Guard::None,
    };
    // Item 038 step 1: no PR for a GREEN that left a report, at the top or kept.
    if let Decision::At(ResumeAt::Pr { .. }) = &decision {
        repairs::report_before_pr(rows, seen, &checkout, &mut gate, &after)?;
    }

    // 3. The item's lines.
    let phase = match (&decision, &guard) {
        // Item 039: a repair stopped before its redo commit resumes at repair.
        (_, repairs::Guard::Repair(_)) => "repair",
        (decision, _) => phase_name(decision),
    };
    progress(&RunEvent::Line(format!(
        "shipmaster: item {id}: {}",
        spec.title()
    )));
    progress(&RunEvent::Resuming {
        id: id.to_string(),
        phase: phase.to_string(),
        branch: branch.to_string(),
    });
    // Item 037: after the redo commit, orq's entry is restored before the new GREEN; item 039:
    // before it, the repair resumes.
    let green_lock = match &decision {
        Decision::At(ResumeAt::Green { lock }) => Some(lock.clone()),
        _ => None,
    };
    repairs::restore_on_resume(rows, guard, &checkout, green_lock.as_deref(), progress)?;
    let at = match decision {
        Decision::At(at) => at,
        Decision::Merged { lock, done } => {
            done.announce(&id, progress);
            return Ok(ItemRun::new(
                spec.clone(),
                &branch,
                Some(&lock),
                done.number,
                &done.url,
                done.head,
                done.merge_commit,
            ));
        }
    };
    // 4. The tracked item, rebuilt from the decision.
    let mut tracked = Item::tracked(lane, rows.caps());
    tracked.apply(Fact::Started);
    if lane == Lane::Behavior {
        tracked.apply(Fact::SpecReady);
    }
    let facts: &[Fact] = match (&at, lane) {
        (ResumeAt::Green { .. }, _) => &[Fact::RedCommitted],
        (ResumeAt::Pr { .. }, Lane::Behavior) => &[Fact::RedCommitted, Fact::GreenCommitted],
        (ResumeAt::Pr { .. }, Lane::Mechanical) => &[Fact::GreenCommitted],
        _ => &[],
    };
    for fact in facts {
        tracked.apply(*fact);
    }

    // 5 and 6. The phase.
    let Resumed {
        ports,
        timeout,
        poll,
        ..
    } = *settings;
    match at {
        ResumeAt::Green { lock } => settings.green(plan, checkout, &lock, tracked, rows, progress),
        ResumeAt::Pr { lock } => {
            let after_change = after_fix
                .as_ref()
                .is_some_and(|(_, good)| good.reason == FixReason::Change);
            let at = PrAt {
                branch: &branch,
                lock,
                after_fix: after_fix.map(|(head, good)| (head, good.head)),
                after_change,
            };
            settings.pr(&plan, at, tracked, rows, progress)
        }
        // `Red` and `Session`, and any later variant: the lane from its session.
        _ => {
            let begin = Begin {
                plan,
                entry: Entry::Resumed { checkout, tracked },
            };
            item_lane(begin, base, timeout, poll, ports, rows, progress)
        }
    }
}

/// The phase a resume line names for `decision`.
fn phase_name(decision: &Decision) -> &'static str {
    match decision {
        Decision::At(ResumeAt::Red) => "red",
        Decision::At(ResumeAt::Green { .. } | ResumeAt::Session) => "green",
        Decision::At(ResumeAt::Pr { .. }) | Decision::Merged { .. } => "pr",
    }
}

/// Where the resume path goes: `resume_at`'s answer, or (item 034) the item ends on a PR
/// merged at HEAD after rule (d2) refused, with the lock that refusal names.
enum Decision {
    At(ResumeAt),
    Merged { lock: String, done: PrDone },
}

/// Item 034 choice 3: after rule (d2) refused, HEAD (`head_read` when item 015's check read
/// it) and the branch's PR, each read once. `Some` only for a PR merged at HEAD with a merge
/// commit; a failed read prints one line and gives `None`, as does any other answer.
fn merged_after_close(
    ports: &PrPorts<'_>,
    branch: &str,
    head_read: Option<String>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Option<PrDone> {
    let failed = |why: &str, progress: &mut dyn FnMut(&RunEvent)| {
        merge_check_failed(branch, why, progress);
    };
    let text = match head_read {
        Some(text) => text,
        None => match ports.green.history.head() {
            Ok(text) => text,
            Err(error) => {
                failed(&tool_why(&error), progress);
                return None;
            }
        },
    };
    let Some(head) = Sha::parse(&text) else {
        failed(
            &format!("HEAD is not a commit id: {}", first_line(&text)),
            progress,
        );
        return None;
    };
    match ports.hosting.pull_request(branch) {
        Ok(found) => found.and_then(|pr| merged_at(&pr, head)),
        Err(error) => {
            failed(&tool_why(&error), progress);
            None
        }
    }
}

/// Item 034 Behavior step 4's one line: a read the merge check needs failed.
fn merge_check_failed(branch: &str, why: &str, progress: &mut dyn FnMut(&RunEvent)) {
    progress(&RunEvent::Line(format!(
        "shipmaster: could not check whether the PR of {branch} is merged: {}",
        safe(why)
    )));
}

/// A failed read's `<why>` (item 034 Behavior step 4).
fn tool_why(error: &ToolError) -> String {
    match error {
        ToolError::Failed { what, detail }
        | ToolError::TimedOut { what, detail }
        | ToolError::Cancelled { what, detail } => {
            format!("{what} failed: {}", first_line(detail))
        }
        ToolError::Missing { program } => format!("{program} is not installed or not on PATH"),
        ToolError::Refused(refusal) => first_line(refusal.text()).to_owned(),
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// The newest fix attempt of an item that ended `ok` with a fix commit (item 015 choice 13).
struct GoodFix {
    /// HEAD after the fix.
    commit: Sha,
    /// The head CI or review judged before the fix.
    head: Sha,
    /// Its start row's lock.
    lock: Option<String>,
    /// Item 147: why it started.
    reason: FixReason,
}

fn last_good_fix(rows: &[JournalRow], item: &str) -> Option<GoodFix> {
    let fix = |key: &AttemptKey| key.item() == item && key.phase() == Phase::Fix;
    let (attempt, commit) = rows
        .iter()
        .filter_map(|row| match row {
            JournalRow::End(end) if fix(end.key()) && end.result() == AttemptResult::Ok => {
                end.fix_commit().map(|commit| (end.key().attempt(), commit))
            }
            _ => None,
        })
        .max_by_key(|(attempt, _)| *attempt)?;
    rows.iter().find_map(|row| match row {
        JournalRow::Start(start) if fix(start.key()) && start.key().attempt() == attempt => {
            let (reason, head) = start.fix()?;
            Some(GoodFix {
                commit,
                head,
                lock: start.lock().map(str::to_owned),
                reason,
            })
        }
        _ => None,
    })
}

fn strs(paths: &[String]) -> Vec<&str> {
    paths.iter().map(String::as_str).collect()
}
