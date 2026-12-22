//! Item 015: `run_with_fixes`, which is `run_resumable` with a fix session for a CI failure or
//! a Blocking review. The fix hook is the journal's rows: they write the fix rows, replay the
//! rounds and run each round's session and facts.

use super::*;

/// `orq run` without `--dry-run`: `run_resumable`, with a fix session for a CI failure or a
/// Blocking review, up to the caps 2 and 2, in the order under Behavior.
pub fn run_with_fixes(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &FixPorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<ItemRun, Refusal> {
    run_with_fixes_events(project, item, base, timeout, poll, ports, &mut |event| {
        progress(&event.to_string())
    })
}

/// `run_with_fixes`, reporting typed events (item 079).
pub fn run_with_fixes_events(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &FixPorts<'_>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<ItemRun, Refusal> {
    let resume = ports.resume;
    let settings = Resumed {
        ports: resume.journal.pr,
        base,
        timeout,
        poll,
    };
    let first = |plan: &Plan, git_dir: &Path| first_reads(plan, git_dir, base, resume);
    locked(project, item, resume.journal, first, |plan, git_dir| {
        resumable(plan, git_dir, &settings, resume, Some(ports), progress)
    })
}

/// The fix Next line: what a person checks and runs after a fix round stopped.
fn fix_next(head: Sha, branch: &str, n: u64) -> String {
    let h = head.as_str();
    format!(
        "check git status and git diff --name-only {h} HEAD on {branch} for test files, .shipcraft.toml and .shipcraft/ before you keep anything (shipmaster pushed nothing after PR #{n}'s head); finish the fix by hand on {branch} (to drop the fix: git stash push --include-untracked, then git reset --keep {h}), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}; shipmaster run starts no second fix session at {h}"
    )
}

/// The newest fix attempt of `item`, when it judged `head` and ended `refused` or `failed`
/// (choice 13): its number and result. Item 150: a noted attempt that ended `interrupted`, or
/// has no end, is skipped for the one before it.
fn ended_at(rows: &[JournalRow], item: &str, head: Sha) -> Option<(u32, AttemptResult)> {
    let mut starts: Vec<&AttemptStart> = rows
        .iter()
        .filter_map(|row| match row {
            // Item 147: the rule looks at the newest ci or review row, not at a change row.
            JournalRow::Start(start)
                if start.key().item() == item
                    && start.key().phase() == Phase::Fix
                    && start.fix().is_some_and(|(r, _)| r != FixReason::Change) =>
            {
                Some(start)
            }
            _ => None,
        })
        .collect();
    starts.sort_by_key(|start| std::cmp::Reverse(start.key().attempt()));
    let end_of = |start: &AttemptStart| {
        rows.iter().rev().find_map(|row| match row {
            JournalRow::End(end) if end.key() == start.key() => Some(end.result()),
            _ => None,
        })
    };
    let start = starts.into_iter().find(|start| {
        let noted = start.answer().is_some_and(|answer| answer.note());
        !(noted && matches!(end_of(start), None | Some(AttemptResult::Interrupted)))
    })?;
    let (_, judged) = start.fix()?;
    if judged != head {
        return None;
    }
    let result = end_of(start)?;
    matches!(result, AttemptResult::Refused | AttemptResult::Failed)
        .then_some((start.key().attempt(), result))
}

impl Fixes for JournalRows<'_> {
    fn replay(&mut self, tracked: &mut Item, head: Sha) -> Rounds {
        let Some(fix) = self.fix.as_mut() else {
            return tracked.rounds();
        };
        if fix.replayed {
            return tracked.rounds();
        }
        fix.replayed = true;
        let uncapped = fix.uncapped || self.noted_answer();
        let item = self.item.as_str();
        let ours = |key: &AttemptKey, phase| key.item() == item && key.phase() == phase;
        let from = self
            .history
            .iter()
            .rposition(|row| matches!(row, JournalRow::Start(s) if ours(s.key(), Phase::Green)))
            .map_or(0, |green| green + 1);
        // Item 150: each row's reason, judged head and whether its answer had a note.
        let rows: Vec<(FixReason, Sha, bool)> = self.history[from..]
            .iter()
            .filter_map(|row| match row {
                JournalRow::Start(start) if ours(start.key(), Phase::Fix) => {
                    let noted = start.answer().is_some_and(|answer| answer.note());
                    start.fix().map(|(reason, judged)| (reason, judged, noted))
                }
                _ => None,
            })
            .collect();
        // Item 062: a twin with no cap, fed the same reports, gives the journal's peak counts.
        // Not `Item::tracked`: a fresh tracked item is `Queued` and ignores every head.
        let mut twin = Item {
            lane: tracked.lane,
            state: tracked.state,
            tracking: Some(Tracking {
                caps: Caps {
                    ci: u8::MAX,
                    review: u8::MAX,
                },
                head: tracked.head(),
                rounds: tracked.rounds(),
            }),
        };
        let mut peaks = tracked.rounds();
        let mut report = |report: Option<Report>, tracked: &mut Item| {
            for item in [&mut *tracked, &mut twin] {
                match report {
                    Some(report) => {
                        item.report(report);
                    }
                    // Item 150: a noted review says CI passed at its head; a cap reached
                    // before it stands.
                    None => {
                        if let (Some(tracking), false) =
                            (item.tracking.as_mut(), item.state == State::Waiting)
                        {
                            tracking.rounds.ci_failures = 0;
                        }
                    }
                }
            }
            let counts = twin.rounds();
            peaks.ci_failures = peaks.ci_failures.max(counts.ci_failures);
            peaks.review = peaks.review.max(counts.review);
        };
        // Item 147: a change row is never a plain row of its head.
        let plain_after = |i: usize, judged: Sha| {
            rows[i + 1..].iter().any(|&(reason, later, noted)| {
                !noted && reason != FixReason::Change && later == judged
            })
        };
        // Item 147: a later row of this head of the reason `change`, or of any other.
        let later = |i: usize, judged: Sha, change: bool| {
            rows[i + 1..]
                .iter()
                .any(|&(reason, at, _)| at == judged && (reason == FixReason::Change) == change)
        };
        // Item 150: a noted review with no later row of its head with no note.
        let resets = |i: usize, judged: Sha| {
            rows[i + 1..]
                .iter()
                .enumerate()
                .any(|(j, &(reason, later, noted))| {
                    noted
                        && reason == FixReason::Review
                        && later == judged
                        && !plain_after(i + 1 + j, judged)
                })
        };
        for (i, &(reason, judged, noted)) in rows.iter().enumerate() {
            if judged == head {
                continue;
            }
            // Item 147: a change says CI passed at its head, unless a row of that head follows.
            if reason == FixReason::Change {
                if !later(i, judged, false) {
                    report(None, tracked);
                }
                continue;
            }
            if noted {
                // Item 150: a noted row's failure is not counted.
                if reason == FixReason::Review && !plain_after(i, judged) {
                    report(None, tracked);
                }
                continue;
            }
            // Item 016 choice 1: only the newest row of each head counts (item 150: of the
            // rows with no note); a CI row a noted review of its head overrides is not counted.
            // Item 147: nor a CI row a later change of its head hides.
            let hidden = resets(i, judged) || later(i, judged, true);
            if plain_after(i, judged) || (reason == FixReason::Ci && hidden) {
                continue;
            }
            report(Some(Report::Head(judged)), tracked);
            match reason {
                // A review is judged only after CI passed.
                FixReason::Review => {
                    report(
                        Some(Report::Ci {
                            sha: judged,
                            passed: true,
                        }),
                        tracked,
                    );
                    report(
                        Some(Report::Review {
                            sha: judged,
                            approved: false,
                        }),
                        tracked,
                    );
                }
                _ => {
                    report(
                        Some(Report::Ci {
                            sha: judged,
                            passed: false,
                        }),
                        tracked,
                    );
                }
            }
        }
        // Item 150: with a note, or after the note's round in this run, the twin's state and
        // counts, under this run's caps.
        if uncapped {
            if let (Some(ours), Some(theirs)) = (tracked.tracking.as_mut(), twin.tracking.as_ref())
            {
                ours.rounds = theirs.rounds;
                ours.head = theirs.head;
            }
            tracked.state = twin.state;
        }
        peaks
    }

    fn ci_record(&mut self, branch: &str, head: Sha) -> Result<Option<CiRecord>, ToolError> {
        match &self.fix {
            Some(fix) => {
                fix.ports
                    .shipcraft
                    .ci_record(&fix.git_dir, &fix.common_dir, branch, &head)
            }
            None => Ok(None),
        }
    }

    fn ci_mode(&mut self, base: &str) -> Result<CiMode, ToolError> {
        match self.fix.as_ref().and_then(|fix| fix.ports.github) {
            Some((config, _)) => config.ci_mode(base),
            None => Ok(CiMode::Status),
        }
    }

    fn check_runs(&mut self, head: Sha, name: &str) -> Result<Vec<CheckRun>, ToolError> {
        match self.fix.as_ref().and_then(|fix| fix.ports.github) {
            Some((_, checks)) => checks.check_runs(&head, name),
            None => Ok(vec![]),
        }
    }

    fn attempt(&mut self, run: u64) -> Option<Result<ActionsAttempt, ToolError>> {
        let fix = self.fix.as_mut()?;
        let read = fix.ports.actions?.attempt(run);
        // Item 137: GitHub's attempts only go up; an older answer is the highest, not ended.
        Some(read.map(|attempt| {
            let highest = fix.runs.entry(run).or_default();
            if attempt.attempt() < *highest {
                attempt.stale(*highest)
            } else {
                *highest = attempt.attempt();
                attempt
            }
        }))
    }

    fn rerun(&mut self, run: u64) -> Option<Result<(), ToolError>> {
        let rerun = self.fix.as_ref().and_then(|fix| fix.ports.rerun)?;
        Some(rerun.rerun_failed(run))
    }

    fn noted(&self) -> bool {
        self.noted_answer()
    }

    fn replay_again(&mut self) {
        if let Some(fix) = self.fix.as_mut() {
            fix.replayed = false;
            fix.uncapped = true;
        }
    }

    fn round(
        &mut self,
        round: &Round,
        at: &RoundAt<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Sha, Refusal> {
        let (branch, base, n, head) = (at.branch, at.base, round.number, round.head);
        let h = head.as_str();
        let url = round.url.as_str();
        let id = self.item.clone();
        let next = pr_next(branch);
        let description = safe(round.status.description());
        let Some(fix) = &self.fix else {
            return Err(Refusal::new(
                "shipmaster",
                &format!("no fix hook for PR #{n}"),
                "shipmaster starts a fix session only from shipmaster run",
                &next,
            ));
        };
        let ports = fix.ports;
        let (git_dir, common_dir) = (fix.git_dir.clone(), fix.common_dir.clone());

        // Choice 13: no second session for the same failure at the same head; item 150: a
        // note passes it once.
        if let Some((attempt, result)) = ended_at(&self.history, &id, head)
            && !self.noted_answer()
        {
            return Err(Refusal::new(
                "shipmaster",
                &format!(
                    "fix attempt {attempt} of item {id} already ended {} at {h}",
                    result.name()
                ),
                "shipmaster starts another fix session for the same failure only after a person changed something",
                &format!(
                    "fix it by hand on {branch}, or start a review round as AGENTS.md says (a new RED, then a GREEN), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            ));
        }

        // 3. The evidence.
        let evidence = match round.reason {
            // Item 118: a failed GitHub suite check; its runs' logs, kept in the git dir.
            FixReason::Ci if round.github.is_some() => {
                let checks = round.github.as_deref().unwrap_or_default();
                github_evidence(round, checks, ports, &git_dir, branch)?
            }
            FixReason::Review => {
                let comment = ports
                    .notes
                    .blocking_review(n, &head)
                    .map_err(|e| port_refusal(e, &next))?
                    .ok_or_else(|| {
                        Refusal::new(
                            "shipmaster",
                            &format!("no review comment for {h} on PR #{n}"),
                            &format!(
                                "shipcraft/review is failure at {h}: {description}, and no comment this account posted says CHANGES REQUESTED at {h}"
                            ),
                            &format!(
                                "read the review on {url} and start a review round on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                            ),
                        )
                    })?;
                FixEvidence::review(head, &round.status, url, &comment)
            }
            _ => {
                let record = match &round.record {
                    Some(record) => record.clone(),
                    None => {
                        let found = ports
                            .shipcraft
                            .ci_record(&git_dir, &common_dir, branch, &head)
                            .map_err(|e| port_refusal(e, &next))?;
                        let Some(record) = found else {
                            return Err(Refusal::new(
                                "shipmaster",
                                &format!("no CI record of Shipcraft at {h}"),
                                &format!(
                                    "shipcraft/ci is failure at {h}: {description}, but Shipcraft's last CI run record on {branch} is not a failed run at {h}, or {}/shipcraft/output/ci.log is missing",
                                    git_dir.display()
                                ),
                                &format!(
                                    "run shipcraft ci --base {base} on {branch} to see the failure, fix it as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                                ),
                            ));
                        };
                        if !record.red_suite() {
                            let code = match safe(record.code()) {
                                code if code.is_empty() => "no code".to_owned(),
                                code => code,
                            };
                            return Err(Refusal::new(
                                "shipmaster",
                                &format!("Shipcraft's CI refused at {h} ({code})"),
                                &safe(record.reason()),
                                &format!(
                                    "run shipcraft ci --base {base} on {branch}, fix what it says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                                ),
                            ));
                        }
                        record
                    }
                };
                FixEvidence::ci(head, &round.status, &record)
            }
        };

        let run = FixRun {
            evidence,
            round: at.round,
            cap: match round.reason {
                FixReason::Review => ports.caps.review,
                _ => ports.caps.ci,
            },
            branch,
            n,
            lock: at.lock,
            next: fix_next(head, branch, n),
            before: next,
        };
        self.fix_session(&run, progress)
            .map_err(|(refusal, _)| refusal)
    }

    fn message(&mut self, progress: &mut dyn FnMut(&RunEvent)) -> Option<PendingAnswer> {
        let fix = self.fix.as_ref()?;
        let (store, project) = fix.ports.answers?;
        let wall = fix.ports.resume.journal.wall;
        let answers = read_answers(store, wall, &mut self.unread, progress)?;
        let answer = pending_carried_answer(&answers, project, &self.item, &self.history)?;
        let message = matches!(
            answer.choice(),
            PendingChoice::Change | PendingChoice::Retry
        );
        (message && answer.note().is_some()).then(|| answer.clone())
    }

    fn not_ready(&mut self, branch: &str, head: Sha) -> Option<String> {
        let fix = self.fix.as_ref()?;
        let green = fix.ports.resume.journal.pr.green;
        let folder = safe(&fix.root.display().to_string());
        let unread = |e: ToolError| Some(format!("{folder} cannot be read: {}", error_detail(&e)));
        let current = match green.run.vcs.current_branch() {
            Ok(current) => current,
            Err(e) => return unread(e),
        };
        let at = match green.history.head() {
            Ok(text) => Sha::parse(&text),
            Err(e) => return unread(e),
        };
        if current != branch || at != Some(head) {
            return Some(format!("{folder} is not on {branch} at {}", head.as_str()));
        }
        match green.run.vcs.changed_paths() {
            Ok(paths) if paths.is_empty() => None,
            Ok(_) => Some(format!("{folder} has changes")),
            Err(e) => unread(e),
        }
    }

    fn change(
        &mut self,
        message: PendingAnswer,
        at: &ChangeAt<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Changed, Refusal> {
        let (branch, h, n) = (at.branch, at.head, at.number);
        let stop = change_next(h, branch, n);
        // `<k>`: the item's change rows since its last GREEN start, plus one.
        let k = self
            .since_green()
            .iter()
            .filter(|row| {
                matches!(row, JournalRow::Start(s)
                    if s.key().item() == self.item.as_str()
                        && s.fix().is_some_and(|(r, _)| r == FixReason::Change))
            })
            .count()
            + 1;
        self.carry = Some(message);
        let run = FixRun {
            evidence: FixEvidence::change(h, n),
            round: u8::try_from(k).unwrap_or(u8::MAX),
            cap: 0,
            branch,
            n,
            lock: at.lock,
            next: stop.clone(),
            before: pr_next(branch),
        };
        let refusal = match self.fix_session(&run, progress) {
            Ok(c) => return Ok(Changed::Good(c)),
            Err((refusal, false)) => return Err(refusal),
            Err((refusal, true)) => refusal,
        };
        // Choice 4: nothing left (the item's branch at H, a clean tree) waits again.
        if self.not_ready(branch, h).is_some() {
            return Err(refusal);
        }
        let (what, why) = (refusal.what().to_owned(), refusal.why().to_owned());
        let shown = Refusal::new(
            "shipmaster",
            &what,
            &why,
            &format!(
                "shipmaster waits for your merge of PR #{n} again; ask again in other words, or merge it; a changed test needs a new RED, and behavior the item file does not ask for needs a new item"
            ),
        );
        for line in shown.text().lines() {
            progress(&RunEvent::Line(line.to_owned()));
        }
        // Without the end row, the same message would open the round again.
        if !self.close(progress) {
            return Err(Refusal::new("shipmaster", &what, &why, &stop));
        }
        Ok(Changed::Nothing)
    }

    fn changed(&self) -> bool {
        let ok = |key: &AttemptKey| {
            self.history.iter().any(|row| {
                matches!(row, JournalRow::End(end) if end.key() == key && end.result() == AttemptResult::Ok)
            })
        };
        self.since_green().iter().any(|row| {
            matches!(row, JournalRow::Start(s)
                if s.key().item() == self.item.as_str()
                    && s.fix().is_some_and(|(r, _)| r == FixReason::Change)
                    && ok(s.key()))
        })
    }
}

/// Item 147: the Next of a change round that stopped.
fn change_next(head: Sha, branch: &str, n: u64) -> String {
    let h = head.as_str();
    format!(
        "check git status and git diff --name-only {h} HEAD on {branch} (shipmaster pushed nothing after PR #{n}'s head); to drop the change: git stash push --include-untracked, then git switch {branch}, then git reset --keep {h}; with {branch} checked out and a clean tree at {h}, run shipmaster run again: it waits for your merge of PR #{n}, and takes another change"
    )
}

/// A fix session to run: the evidence, its round and cap, where it runs and its Next lines.
struct FixRun<'r> {
    evidence: FixEvidence,
    round: u8,
    cap: u8,
    branch: &'r str,
    n: u64,
    /// The lock the start row names.
    lock: Option<&'r str>,
    /// The Next of a stop once the session is under way.
    next: String,
    /// The Next of a stop before its `fix started` line.
    before: String,
}

impl JournalRows<'_> {
    /// The rows of every item since this item's last GREEN start: callers filter by item.
    fn since_green(&self) -> &[JournalRow] {
        let item = self.item.as_str();
        let from = self
            .history
            .iter()
            .rposition(|row| {
                matches!(row, JournalRow::Start(s)
                    if s.key().item() == item && s.key().phase() == Phase::Green)
            })
            .map_or(0, |green| green + 1);
        &self.history[from..]
    }

    /// Steps 4 to 6 of a fix round: the brief, the config, the session and its facts. `Err`
    /// holds whether a session ran whose facts were judged or that did not start (item 147).
    fn fix_session(
        &mut self,
        run: &FixRun<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Sha, (Refusal, bool)> {
        let stop = |refusal| (refusal, false);
        let Some(fix) = &self.fix else {
            return Err(stop(Refusal::new(
                "shipmaster",
                "no fix hook",
                "shipmaster starts a fix session only from shipmaster run",
                &run.before,
            )));
        };
        let ports = fix.ports;
        let green = ports.resume.journal.pr.green;
        let (plan, root, git_dir) = (fix.plan.clone(), fix.root.clone(), fix.git_dir.clone());
        let timeout = fix.timeout;
        let (branch, n, evidence) = (run.branch, run.n, &run.evidence);
        let (head, reason) = (evidence.head(), evidence.reason());
        let id = self.item.clone();
        let next = &run.next;

        // 4. The brief on the behavior lane, then the config.
        let spec = plan.item();
        let brief = match spec.lane() {
            Lane::Behavior => {
                let brief = green
                    .run
                    .briefs
                    .brief(Phase::Green)
                    .map_err(|e| stop(port_refusal(e, &run.before)))?;
                Some(brief.ok_or_else(|| {
                    stop(Refusal::new(
                        "shipmaster",
                        "no GREEN brief for the fix session",
                        ".shipcraft/briefs/green.md does not exist, and the fix session of a behavior item follows it",
                        &run.before,
                    ))
                })?)
            }
            Lane::Mechanical => None,
        };
        ports
            .shipcraft
            .protected(&[])
            .map_err(|e| stop(port_refusal(e, &run.before)))?;

        // 5. The session.
        let (r, cap) = (run.round, run.cap);
        let role = plan.green().clone();
        progress(&RunEvent::FixStarted {
            role: role.to_string(),
            reason,
            round: r,
            cap,
            head,
        });
        // Item 018: with packs, the pack comes before the start row, which holds its version.
        let path = spec.path().unwrap_or_default();
        let packed = self
            .make_pack(
                PackKind::Fix,
                spec,
                path,
                None,
                Some((evidence, r, cap)),
                progress,
            )
            .map_err(stop)?;
        self.begin(
            Phase::Fix,
            &role,
            run.lock.map(|lock| (lock, None)),
            Some((reason, head)),
        )
        .map_err(|e| stop(port_refusal(e, next)))?;
        let prompt = match packed {
            Some(text) => text,
            None => {
                let mut prompt = FixPrompt::new(spec, path, evidence, r, cap);
                if let Some(brief) = &brief {
                    prompt = prompt.with_brief(brief);
                }
                prompt.to_string()
            }
        };
        let request = SessionRequest::new(&role, Phase::Fix, &root, &prompt, timeout)
            .with_session_dir(&git_dir);
        let request = self.noted(request, progress);
        let change = reason == FixReason::Change;
        let end = green.run.agents.run(&request).map_err(|e| {
            // Item 147: a change's agent that could not start may have left nothing.
            let judged = change && !matches!(e, ToolError::Cancelled { .. });
            (port_refusal(e, next), judged)
        })?;
        self.session(&end);
        let how = session_how(&end, request.timeout());
        progress(&RunEvent::Line(format!("shipmaster: fix ended: {how}")));

        // 6. The facts, never the session's words; its final message precedes a refusal.
        let facts = FixFacts {
            green,
            fix: ports,
            branch,
            head,
            n,
            id: &id,
            reason,
            round: r,
            agent: &role.agent,
            how: &how,
            end: &end,
            next,
            own: (change && spec.lane() == Lane::Behavior).then_some(path),
        };
        let new = match facts.check(progress) {
            Ok(new) => new,
            Err(refusal) => {
                if let Some(message) = end.final_message() {
                    progress(&RunEvent::Line("shipmaster: fix final message:".to_owned()));
                    for line in message.lines() {
                        progress(&RunEvent::Line(shown_line(line)));
                    }
                }
                return Err((refusal, change));
            }
        };
        self.finish(None, Some(new))
            .map_err(|e| stop(port_refusal(e, next)))?;
        progress(&RunEvent::FixCommitted { head: new });
        Ok(new)
    }
}

/// What orq checks after a fix session ended (item 015 choice 9).
struct FixFacts<'f> {
    green: &'f GreenPorts<'f>,
    fix: &'f FixPorts<'f>,
    branch: &'f str,
    /// The head CI or review judged.
    head: Sha,
    n: u64,
    id: &'f str,
    reason: FixReason,
    round: u8,
    agent: &'f str,
    how: &'f str,
    end: &'f SessionEnd,
    /// The fix Next line.
    next: &'f str,
    /// Item 147: the item's own file, protected in a change round on the behavior lane.
    own: Option<&'f str>,
}
impl FixFacts<'_> {
    fn refuse(&self, what: &str, why: &str) -> Refusal {
        Refusal::new("shipmaster", what, why, self.next)
    }
    fn tool(&self, error: ToolError) -> Refusal {
        port_refusal(error, self.next)
    }

    /// `Ok` is HEAD after the fix, once every fact holds.
    fn check(&self, progress: &mut dyn FnMut(&RunEvent)) -> Result<Sha, Refusal> {
        let (vcs, history) = (self.green.run.vcs, self.green.history);
        let (branch, agent, how) = (self.branch, self.agent, self.how);
        let h = self.head.as_str();

        // 1. A clean end within its time.
        if self.end.timed_out() || self.end.exit_code() != Some(0) {
            return Err(self.refuse(
                &format!("the fix session did not end cleanly ({agent}, {how})"),
                "shipmaster judges a fix only after a session that exited 0 within its time",
            ));
        }

        // 2. Still on the item's branch.
        let current = vcs.current_branch().map_err(|e| self.tool(e))?;
        if current != branch {
            return Err(self.refuse(
                &format!(
                    "the fix session left {branch}: {} is checked out",
                    safe(&current)
                ),
                "shipmaster reads a fix's facts only on the item's branch",
            ));
        }

        // 3. HEAD, with the judged head still under it.
        let mut new = self.read_head()?;
        let moved = new != self.head;
        if moved && !history.contains(h).map_err(|e| self.tool(e))? {
            return Err(self.refuse(
                &format!("the fix session rewrote {branch}"),
                &format!(
                    "{h}, the PR head CI and review judged, is no longer an ancestor of HEAD {}; shipmaster judges only commits on top of it",
                    new.as_str()
                ),
            ));
        }

        // 4. The working tree.
        let dirty = vcs.changed_paths().map_err(|e| self.tool(e))?;
        match (moved, dirty.is_empty()) {
            (true, false) => {
                return Err(self.refuse(
                    &format!("the fix session left a partial fix ({agent}, {how})"),
                    &format!(
                        "it committed after {h} and left {} changed path(s) uncommitted, and shipmaster cannot tell which belong with its commits",
                        dirty.len()
                    ),
                ));
            }
            (false, true) => {
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("the fix session changed nothing ({agent}, {how})"),
                    &format!("no commit on {branch} after {h} and no change in the working tree"),
                    &format!(
                        "read the fix session's final message above, if any; if the fix needs a behavior change or a new or changed test, run a new RED, then a GREEN on {branch} as AGENTS.md says; otherwise fix it by hand; then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {}",
                        self.n
                    ),
                ));
            }
            (false, false) => {
                let hits = self.protected(&dirty)?;
                if !hits.is_empty() {
                    return Err(self.protected_refusal(&hits, "left in the tree"));
                }
                let message = format!(
                    "fix: {} round {} for item {}",
                    self.reason.name(),
                    self.round,
                    self.id
                );
                // Item 147: on the behavior lane, a change's commit says what it may add.
                let full = match self.own {
                    Some(_) => format!(
                        "{message}\n\nA person asked for this change before the merge of PR #{}. It may add behavior that the item file asks for and no test covers; the review of that PR judges it.",
                        self.n
                    ),
                    None => message.clone(),
                };
                let write = self.green.run.vcs_write;
                write.stage_all().map_err(|e| self.tool(e))?;
                write.commit(&full).map_err(|e| self.tool(e))?;
                progress(&RunEvent::Line(format!("shipmaster: commit: {message}")));
                new = self.read_head()?;
            }
            (true, true) => {}
        }

        // 5. What the fix's commits changed since the judged head.
        let changed = self
            .fix
            .range
            .changed_from(&self.head)
            .map_err(|e| self.tool(e))?;
        if changed.is_empty() {
            return Err(self.refuse(
                &format!("the fix session's commits change nothing against {h}"),
                "its commits undo each other, so CI and review would judge the same tree again",
            ));
        }
        let hits = self.protected(&changed)?;
        if !hits.is_empty() {
            return Err(self.protected_refusal(&hits, &format!("committed after {h}")));
        }
        Ok(new)
    }

    fn read_head(&self) -> Result<Sha, Refusal> {
        let text = self.green.history.head().map_err(|e| self.tool(e))?;
        Sha::parse(&text).ok_or_else(|| {
            self.refuse(
                &format!(
                    "HEAD of {} is not a commit id: {}",
                    self.branch,
                    safe(&text)
                ),
                "shipmaster reads a fix's facts only for a full commit id",
            )
        })
    }

    /// The protected rule (choice 8): core's own paths, then the ones Shipcraft's config
    /// protects; in the list's order, each once.
    fn protected(&self, paths: &[String]) -> Result<Vec<String>, Refusal> {
        let marked = self
            .fix
            .shipcraft
            .protected(paths)
            .map_err(|e| self.tool(e))?;
        let mut hits: Vec<String> = vec![];
        for path in paths {
            let core = path == ".shipcraft.toml" || path.starts_with(".shipcraft/");
            let own = self.own == Some(path.as_str());
            if (core || own || marked.contains(path)) && !hits.contains(path) {
                hits.push(path.clone());
            }
        }
        Ok(hits)
    }

    fn protected_refusal(&self, hits: &[String], place: &str) -> Refusal {
        let (branch, n, h) = (self.branch, self.n, self.head.as_str());
        let shown: Vec<String> = hits.iter().map(|path| safe(path)).collect();
        let own = match self.own {
            Some(own) if hits.iter().any(|path| path == own) => {
                "; and a change never edits the item's own file, which says what behavior it may add"
            }
            _ => "",
        };
        Refusal::new(
            "shipmaster",
            &format!(
                "the fix session changed protected paths on {branch}: {}",
                shown.join(", ")
            ),
            &format!(
                "a fix changes no test file (the test globs of .shipcraft.toml), no file its test_command or check names, no .shipcraft.toml and nothing under .shipcraft/; with no open lock, Shipcraft's hook allows it, so shipmaster checks it ({place}){own}"
            ),
            &format!(
                "set the fix aside (git stash push --include-untracked, then git reset --keep {h} on {branch}; shipmaster pushed nothing after PR #{n}'s head) or undo its changes to those paths in a new commit; never run shipcraft pr while they are on {branch}; then finish the fix by hand, run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
            ),
        )
    }
}

/// Item 118, choice 8: each failed run's log kept at `<git dir>/orq/github-ci-<run>.log`, and
/// the evidence that names them; a refusal with no log.
fn github_evidence(
    round: &Round,
    checks: &[CheckRun],
    ports: &FixPorts<'_>,
    git_dir: &Path,
    branch: &str,
) -> Result<FixEvidence, Refusal> {
    let (n, head, url) = (round.number, round.head, round.url.as_str());
    let h = head.as_str();
    let next = format!(
        "read the failed check on {url}, fix it on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
    );
    let mut runs: Vec<u64> = vec![];
    for run in checks.iter().filter_map(CheckRun::run) {
        if !runs.contains(&run) {
            runs.push(run);
        }
    }
    // Every failed check needs its Actions run's log; one without a run refuses the round.
    let why = if runs.is_empty() {
        Some("no failed check names a GitHub Actions run")
    } else if checks.iter().any(|c| c.run().is_none()) {
        Some("a failed check names no GitHub Actions run")
    } else {
        None
    };
    let (Some((_, github)), None) = (ports.github, why) else {
        return Err(Refusal::new(
            "shipmaster",
            &format!("no GitHub CI log at {h}"),
            &format!(
                "{} at {h}, and {}",
                safe(round.status.description()),
                why.unwrap_or("no failed check names a GitHub Actions run")
            ),
            &next,
        ));
    };
    let mut logs: Vec<(u64, String)> = vec![];
    for run in runs {
        let leaf = format!("orq/github-ci-{run}.log");
        github
            .failed_log(run, git_dir, &leaf)
            .map_err(|e| port_refusal(e, &next))?;
        logs.push((
            run,
            crate::paths::join(git_dir, &leaf).display().to_string(),
        ));
    }
    let logs: Vec<(u64, &str)> = logs
        .iter()
        .map(|(run, path)| (*run, path.as_str()))
        .collect();
    Ok(FixEvidence::github(head, &round.status, checks, &logs))
}
