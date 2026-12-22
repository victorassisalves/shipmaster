//! Item 137: when every failed check is a job GitHub gave no runner, shipmaster asks GitHub
//! to rerun the failed jobs of each run (`gh run rerun <run> --failed`), waits for each
//! rerun to end, and goes on. At most twice for one run, counted by GitHub's attempts.

use super::*;

/// The reruns of one run, at most: attempts 1 and 2 are rerun, 3 is not (choice 2).
const RERUNS: u32 = 2;

/// The reads of one rerun, at most, one poll apart (choice 4).
const RERUN_READS: u32 = 120;

/// The head whose CI was judged, and this run's last `shipcraft pr` refusal, if any.
pub(super) struct Judged<'r> {
    pub(super) head: Sha,
    pub(super) refused: Option<&'r Refusal>,
}

/// How one rerun ended.
struct Ended {
    run: u64,
    /// The attempt that was judged.
    k: u32,
    conclusion: String,
}

/// The refusal of a rerun call that failed: the token is named only for a failed exit.
fn call_refusal(error: ToolError, next: &str) -> Refusal {
    let next = match error {
        ToolError::Failed { .. } => format!(
            "check that gh's token may rerun workflows (if not, rerun the failed jobs on the run's page on GitHub instead), then {next}"
        ),
        _ => next.to_owned(),
    };
    port_refusal(error, &next)
}

impl PrStage<'_> {
    /// Item 137's steps 1 to 5 after item 136 judged `lost`: the `no runner at` line, the
    /// calls, the waits, the PR and the checkout read again, then the judgement goes on.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rerun_lost(
        &self,
        title: &str,
        body: &str,
        at: Judged<'_>,
        lost: Box<Lost>,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PrDone, Refusal> {
        let head = at.head;
        let refused = at.refused.cloned();
        let mut lost = lost;
        loop {
            progress(&RunEvent::Line(lost.line.clone()));
            // 1. A run at attempt 3 or later: item 136's refusal.
            if lost.runs.iter().any(|&(_, k)| k > RERUNS) {
                return Err(lost.refusal);
            }
            let judge = Judge {
                hosting: self.ports.hosting,
                id: self.id,
                base: self.base,
                branch: self.branch,
                head,
                refused: refused.as_ref(),
                clock: self.ports.clock,
                poll: self.poll,
                resumed: true,
                continued: false,
            };
            // 2. The PR again, then each call.
            if let Err(end) = self.reread(&judge, tracked, rows, progress) {
                return *end;
            }
            let runs = lost.runs.clone();
            let next = lost.refusal.next().to_owned();
            for &(run, k) in &runs {
                match rows.fixes().and_then(|fixes| fixes.rerun(run)) {
                    None => return Err(lost.refusal),
                    Some(Ok(())) => progress(&RunEvent::Line(format!(
                        "shipmaster: asked GitHub for rerun {k} of {RERUNS}: gh run rerun {run} --failed"
                    ))),
                    Some(Err(error)) => return Err(call_refusal(error, &next)),
                }
            }
            // 3. Each rerun, until it ends.
            let mut ended = vec![];
            for &(run, k) in &runs {
                let (conclusion, n) = self.await_rerun(run, k, lost.number, rows, progress)?;
                progress(&RunEvent::Line(format!(
                    "shipmaster: rerun {k} of {RERUNS} ended {}: run {run}, attempt {n}",
                    safe(&conclusion)
                )));
                ended.push(Ended { run, k, conclusion });
            }
            // 4. The PR again, a cancelled rerun, then the checkout.
            let pr = match self.reread(&judge, tracked, rows, progress) {
                Ok(pr) => pr,
                Err(end) => return *end,
            };
            let cancelled: Vec<&Ended> = ended
                .iter()
                .filter(|e| e.conclusion == "cancelled")
                .collect();
            if let Some(first) = cancelled.first() {
                let (run, k, n, h) = (first.run, first.k, lost.number, head.as_str());
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("rerun {k} of {RERUNS} of Actions run {run} was cancelled on PR #{n}"),
                    &format!(
                        "the rerun ended cancelled and the PR is still open at {h}, so it says nothing about the code; shipmaster started no fix session and counted no CI round"
                    ),
                    &lost_next(&cancelled.iter().map(|e| e.run).collect::<Vec<_>>()),
                ));
            }
            self.checkout(head)?;
            // 5. Every rerun passed: `shipcraft pr` again, as after a fix.
            if ended.iter().all(|e| e.conclusion == "success") {
                return self.pr_steps(title, body, head, false, tracked, rows, progress);
            }
            // Else the PR is judged as on a resume (item 136).
            match judge.found(pr, tracked, rows, progress) {
                Ok(open) => return self.wait(open, head, tracked, rows, progress),
                Err(Stop::Round(round)) => {
                    self.round(&round, tracked, rows, progress)?;
                    let head = self.head()?;
                    return self.pr_steps(title, body, head, false, tracked, rows, progress);
                }
                Err(Stop::GoOn) => {
                    return self.pr_steps(title, body, head, true, tracked, rows, progress);
                }
                Err(Stop::NoRunner(again)) => lost = again,
                Err(Stop::Replayed(replayed)) => {
                    return Err(self.replayed(&replayed, rows, progress));
                }
                Err(stop) => return Err(stopped(stop)),
            }
        }
    }

    /// Steps 2 and 4: the branch's PR read again. `Ok` is the PR open at the judged head;
    /// `Err` is how the item ends: merged at that head, the merge wait, or a refusal.
    fn reread(
        &self,
        judge: &Judge<'_>,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PullRequest, Box<Result<PrDone, Refusal>>> {
        let head = judge.head;
        let pr = judge
            .pull_request()
            .map_err(|stop| Box::new(Err(stopped(stop))))?;
        if pr.state() == PrState::Open && pr.head() == head {
            return Ok(pr);
        }
        if let Some(done) = merged_at(&pr, head) {
            done.announce(self.id, progress);
            return Err(Box::new(Ok(done)));
        }
        if pr.state() == PrState::Merged && pr.head() == head {
            // Merged with no merge commit yet: the wait reads it again.
            return Err(Box::new(self.wait(pr, head, tracked, rows, progress)));
        }
        // Closed, or at another head: step 5's refusal of a resumed PR.
        Err(Box::new(match judge.found(pr, tracked, rows, progress) {
            Ok(open) => self.wait(open, head, tracked, rows, progress),
            Err(stop) => Err(stopped(stop)),
        }))
    }

    /// Step 3: one run read until an attempt after `k` has a conclusion: that conclusion and
    /// that attempt.
    fn await_rerun(
        &self,
        run: u64,
        k: u32,
        n: u64,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<(String, u32), Refusal> {
        let next =
            format!("wait until the run ends (gh run watch {run}), then run shipmaster run again");
        let poll = self.poll.as_secs();
        let (mut read, mut failed) = (0, 0);
        loop {
            read += 1;
            let answer = rows.fixes().and_then(|fixes| fixes.attempt(run));
            let answer = answer.unwrap_or_else(|| {
                Err(ToolError::Failed {
                    what: "gh api".into(),
                    detail: "shipmaster has no port to read Actions runs".into(),
                })
            });
            let timed_out = answer.as_ref().is_err_and(ToolError::timed_out);
            match answer {
                Ok(attempt) => {
                    failed = 0;
                    if attempt.attempt() > k
                        && let Some(conclusion) = attempt.conclusion()
                    {
                        return Ok((conclusion.to_owned(), attempt.attempt()));
                    }
                }
                Err(
                    ToolError::Failed { what, detail }
                    | ToolError::TimedOut { what, detail }
                    | ToolError::Cancelled { what, detail },
                ) => {
                    failed += 1;
                    let (what, detail) = (safe(&what), safe(&detail));
                    if failed >= FAILED_READS {
                        return Err(crate::deadline_coded(
                            timed_out,
                            Refusal::new(
                                "shipmaster",
                                &format!(
                                    "{what} failed {FAILED_READS} times in a row while shipmaster waited for a rerun"
                                ),
                                &detail,
                                &next,
                            ),
                        ));
                    }
                    if read < RERUN_READS {
                        progress(&RunEvent::Line(format!(
                            "shipmaster: {what} failed: {detail}; reading again in {poll} s"
                        )));
                    }
                }
                Err(error) => return Err(port_refusal(error, &next)),
            }
            if read >= RERUN_READS {
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("rerun {k} of {RERUNS} of Actions run {run} has not ended on PR #{n}"),
                    &format!(
                        "shipmaster read it {RERUN_READS} times, {poll} s apart, and GitHub gives it no conclusion yet; it started no fix session and counted no CI round"
                    ),
                    &next,
                ));
            }
            self.ports.clock.sleep(self.poll);
        }
    }

    /// Step 4.2: the checkout must still be on the item's branch at the judged head.
    fn checkout(&self, head: Sha) -> Result<(), Refusal> {
        let (branch, h) = (self.branch, head.as_str());
        let next = format!(
            "put this checkout back on {branch} at {h} (keep anything else on another branch), then run shipmaster run again"
        );
        let green = self.ports.green;
        let current = green
            .run
            .vcs
            .current_branch()
            .map_err(|e| port_refusal(e, &next))?;
        let at = green.history.head().map_err(|e| port_refusal(e, &next))?;
        if current == branch && Sha::parse(&at) == Some(head) {
            return Ok(());
        }
        Err(Refusal::new(
            "shipmaster",
            &format!(
                "the checkout moved while shipmaster waited for a rerun: {} at {}",
                safe(&current),
                safe(&at)
            ),
            &format!("shipmaster goes on only on {branch} at {h}, the commit whose CI it judged"),
            &next,
        ))
    }
}
