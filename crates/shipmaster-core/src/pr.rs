//! Item 009: `orq run` through `shipcraft pr`, the CI and review facts and the merge wait.

use crate::*;
use std::time::Duration;

/// Port: `shipcraft pr`. Never gains a required method.
pub trait ShipcraftPr {
    /// Runs `shipcraft pr --title <title> --body <file>` in the project, `body` written to a
    /// file outside it. `Ok` on exit 0; a Shipcraft refusal is `Refused`.
    fn pr(&self, title: &str, body: &str) -> Result<(), ToolError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PrState {
    Open,
    Closed,
    Merged,
}

/// A pull request as the hosting reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    number: u64,
    state: PrState,
    head: Sha,
    merge_commit: Option<Sha>,
    url: String,
}
impl PullRequest {
    pub fn new(
        number: u64,
        state: PrState,
        head: Sha,
        merge_commit: Option<Sha>,
        url: &str,
    ) -> Self {
        Self {
            number,
            state,
            head,
            merge_commit,
            url: url.into(),
        }
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn state(&self) -> PrState {
        self.state
    }
    pub fn head(&self) -> Sha {
        self.head
    }
    pub fn merge_commit(&self) -> Option<Sha> {
        self.merge_commit
    }
    pub fn url(&self) -> &str {
        &self.url
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusState {
    Success,
    Failure,
    Error,
    Pending,
}

/// One commit status: its context, its own state and its description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitStatus {
    context: String,
    state: StatusState,
    description: String,
}
impl CommitStatus {
    pub fn new(context: &str, state: StatusState, description: &str) -> Self {
        Self {
            context: context.into(),
            state,
            description: description.into(),
        }
    }
    pub fn context(&self) -> &str {
        &self.context
    }
    pub fn state(&self) -> StatusState {
        self.state
    }
    pub fn description(&self) -> &str {
        &self.description
    }
}

/// Port: what orq reads of the hosting. Never gains a required method. Never writes.
pub trait Hosting {
    /// The PR whose head branch is `branch`; `Ok(None)` when there is none.
    fn pull_request(&self, branch: &str) -> Result<Option<PullRequest>, ToolError>;
    /// The PR with this number; a PR that does not exist is an error.
    fn pull_request_number(&self, number: u64) -> Result<PullRequest, ToolError>;
    /// The latest status of each context on `commit`, in the hosting's order.
    fn statuses(&self, commit: &Sha) -> Result<Vec<CommitStatus>, ToolError>;
}

/// Port: time. Never gains a required method.
pub trait Clock {
    fn sleep(&self, duration: Duration);
}

/// The ports `run_pr` uses: `run_green`'s ports and the three above. Never grows.
pub struct PrPorts<'a> {
    green: &'a GreenPorts<'a>,
    pr: &'a dyn ShipcraftPr,
    hosting: &'a dyn Hosting,
    clock: &'a dyn Clock,
}
impl<'a> PrPorts<'a> {
    pub fn new(
        green: &'a GreenPorts<'a>,
        pr: &'a dyn ShipcraftPr,
        hosting: &'a dyn Hosting,
        clock: &'a dyn Clock,
    ) -> Self {
        Self {
            green,
            pr,
            hosting,
            clock,
        }
    }
}

/// Where `run_pr` stopped: state done, after the merge commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrRun {
    item: ItemSpec,
    branch: String,
    lock: String,
    number: u64,
    url: String,
    head: Sha,
    merge_commit: Sha,
}
impl PrRun {
    pub fn item(&self) -> &ItemSpec {
        &self.item
    }
    /// "item/<id>-<slug>".
    pub fn branch(&self) -> &str {
        &self.branch
    }
    /// The RED's lock, closed.
    pub fn lock(&self) -> &str {
        &self.lock
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    /// The PR head CI and review judged: the commit whose lock closed.
    pub fn head(&self) -> Sha {
        self.head
    }
    pub fn merge_commit(&self) -> Sha {
        self.merge_commit
    }
}

/// Text from a port, safe to write in a line: every control character but tab dropped
/// (choice 17), so it cannot move the cursor or forge an `orq:` progress line.
fn safe(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}

/// Item 013 choice 9 (and item 034's rule (d2) path): a PR merged at `head` with a merge
/// commit ends the item. `None` for any other PR. Prints nothing; `PrDone::announce` does.
fn merged_at(pr: &PullRequest, head: Sha) -> Option<PrDone> {
    match (pr.state(), pr.merge_commit()) {
        (PrState::Merged, Some(merge_commit)) if pr.head() == head => Some(PrDone {
            number: pr.number(),
            url: safe(pr.url()),
            head,
            merge_commit,
        }),
        _ => None,
    }
}
impl PrDone {
    /// The merged path's lines: `orq: merged <m>`, then `orq: done: item <id>`.
    fn announce(&self, id: &str, progress: &mut dyn FnMut(&RunEvent)) {
        progress(&RunEvent::Line(format!(
            "shipmaster: merged {}",
            self.merge_commit.as_str()
        )));
        progress(&RunEvent::Line(format!("shipmaster: done: item {id}")));
    }
}

/// Choice 11's Next line: `shipcraft pr` may have pushed the branch and opened its PR.
fn pr_next(branch: &str) -> String {
    format!(
        "check gh pr view {branch} (shipcraft pr may have pushed the branch and opened its PR), fix what failed, then run shipcraft pr on {branch} again and merge the PR yourself"
    )
}

/// Item 157 (E41): step 5's Next line, fit to the PR's state; none sends the person to
/// `shipcraft pr` on the branch, which would open a second PR or overwrite the PR's head.
fn state_next(id: &str, branch: &str, pr: &PullRequest, head: Sha) -> String {
    let (n, x, h) = (pr.number(), pr.head(), head.as_str());
    let x = x.as_str();
    let close = format!(
        "remove the item's worktree and end the item with shipmaster close <queue file> <project> {id} --pr={n}"
    );
    match pr.state() {
        PrState::Merged if pr.head() == head => format!(
            "run shipmaster run again: it finds PR #{n} merged at {h} and ends the item; never run shipcraft pr on {branch} now: it would open a second PR"
        ),
        PrState::Merged => {
            let short: String = h.chars().take(12).collect();
            format!(
                "PR #{n} was merged at {x}: if you want the work of HEAD {h} that it did not take, keep it with git branch kept/{id}-{short} {h} for a new item; then {close}; never run shipcraft pr on {branch} now: it would open a second PR"
            )
        }
        PrState::Closed => format!(
            "decide whether the item goes on: to go on, reopen PR #{n} (gh pr reopen {n}) and run shipmaster run again; else start the item over as AGENTS.md says; never run shipcraft pr on {branch} now: it would open a second PR"
        ),
        PrState::Open => format!(
            "look at PR #{n} first: its head {x} is not HEAD {h} of {branch}; if {x} holds work that {h} does not, put the two together by hand; once PR #{n} is merged, {close}; never run shipcraft pr on {branch} now: it can overwrite {x} or open a second PR"
        ),
    }
}

/// A port error orq writes itself: item 006 choice 17's what and Why lines, and `next`.
fn port_refusal(error: ToolError, next: &str) -> Refusal {
    let timed_out = error.timed_out();
    let refusal = match error {
        ToolError::Refused(refusal) => refusal,
        ToolError::Missing { program } => Refusal::new(
            "shipmaster",
            &format!("{program} is not installed or not on PATH"),
            &format!("shipmaster run starts {program} and could not find it"),
            next,
        ),
        ToolError::Failed { what, detail }
        | ToolError::TimedOut { what, detail }
        | ToolError::Cancelled { what, detail } => Refusal::new(
            "shipmaster",
            &format!("{what} failed"),
            &safe(&detail),
            next,
        ),
    };
    crate::deadline_coded(timed_out, refusal)
}

/// What a CI failure or a Blocking review opened (item 015), for the fix hook.
pub(crate) struct Round {
    pub(crate) reason: FixReason,
    /// The status that opened the round, as the hosting gave it.
    pub(crate) status: CommitStatus,
    /// The head CI and review judged.
    pub(crate) head: Sha,
    pub(crate) number: u64,
    /// The PR's url, safe to show.
    pub(crate) url: String,
    /// The CI record a `shipcraft/ci` error was judged by, read once (item 015 choice 4).
    pub(crate) record: Option<CiRecord>,
    /// Item 118: the failed check runs of a GitHub suite check, in recheck mode.
    pub(crate) github: Option<Vec<CheckRun>>,
}

/// Where a round runs: what the PR stage knows beyond the round.
pub(crate) struct RoundAt<'r> {
    pub(crate) base: &'r str,
    pub(crate) branch: &'r str,
    /// The lock the fix's start row names: the item's closed lock on the behavior lane.
    pub(crate) lock: Option<&'r str>,
    /// The round's number, as the state machine counts it.
    pub(crate) round: u8,
}

/// The fix hook of `run_with_fixes` (item 015). Only its rows have one, so every earlier entry
/// point keeps item 009's table and refusals.
pub(crate) trait Fixes {
    /// Once per run, right before the PR stage's first judgement: the item's fix rows since its
    /// last green start, the newest row of each head, replayed into `tracked`, except the rows at
    /// `head` (item 015 choice 13, item 016 choice 1). Returns the peak count of each reason over
    /// the same rows replayed with no cap, never below `tracked.rounds()` (item 062); the tracked
    /// item's `rounds()` when it does not replay.
    fn replay(&mut self, tracked: &mut Item, head: Sha) -> Rounds;
    /// Shipcraft's CI record at `head`, which a `shipcraft/ci` error is judged by (choice 4).
    fn ci_record(&mut self, branch: &str, head: Sha) -> Result<Option<CiRecord>, ToolError>;
    /// Item 118: the CI mode of the base's config; `Status` without GitHub's ports.
    fn ci_mode(&mut self, base: &str) -> Result<CiMode, ToolError>;
    /// Item 118: the latest check runs named `name` at `head`; none without GitHub's ports.
    fn check_runs(&mut self, head: Sha, name: &str) -> Result<Vec<CheckRun>, ToolError>;
    /// Item 136: the last attempt of an Actions run; `None` without the Actions port.
    fn attempt(&mut self, run: u64) -> Option<Result<ActionsAttempt, ToolError>>;
    /// Item 137: `gh run rerun <run> --failed`; `None` without the rerun port.
    fn rerun(&mut self, run: u64) -> Option<Result<(), ToolError>>;
    /// Item 150: the answer this run carries has a note no session took yet.
    fn noted(&self) -> bool;
    /// Item 150: after the note's round, the replay runs once more, with no cap.
    fn replay_again(&mut self);
    /// A round in state fix: the same-head check, the evidence, the session and its facts.
    /// `Ok` is HEAD after a good fix, whose `ok` row is written.
    fn round(
        &mut self,
        round: &Round,
        at: &RoundAt<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Sha, Refusal>;
    /// Item 147: the message the answers give for the rows as they are now; `None` without
    /// one, or when the answers cannot be read (their line at most once in a run).
    fn message(&mut self, progress: &mut dyn FnMut(&RunEvent)) -> Option<PendingAnswer>;
    /// Item 147: the rest of the `waits` line when the checkout is not on `branch` at `head`
    /// with a clean tree; `None` when it is.
    fn not_ready(&mut self, branch: &str, head: Sha) -> Option<String>;
    /// Item 147: the change round `message` asks for.
    fn change(
        &mut self,
        message: PendingAnswer,
        at: &ChangeAt<'_>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Changed, Refusal>;
    /// Item 147: the journal has an `ok` change row since the item's last GREEN start.
    fn changed(&self) -> bool;
}

/// Item 147: where a change round runs: the head the run waits at and its PR.
pub(crate) struct ChangeAt<'c> {
    pub(crate) branch: &'c str,
    pub(crate) head: Sha,
    pub(crate) number: u64,
    /// The lock a fix's start row names.
    pub(crate) lock: Option<&'c str>,
}

/// Item 147: how a change round ended, when the run goes on.
pub(crate) enum Changed {
    /// Nothing was left: the run waits again.
    Nothing,
    /// The `ok` row with this commit is written.
    Good(Sha),
}

/// Item 147: the sentence the PR body gets after a good change on the behavior lane.
const CHANGE_BODY: &str = "A person asked for a change after this PR was green. It may add behavior that the item file asks for and no test covers; this review judges that behavior against the item file.";

/// Item 147: the refusal when the PR does not take the change `c` that a run made from `h`.
fn change_moved(id: &str, branch: &str, pr: &PullRequest, h: Sha, c: Sha) -> Option<Refusal> {
    let (n, x, c) = (pr.number(), pr.head(), c.as_str());
    let state = match pr.state() {
        PrState::Open => "open",
        PrState::Merged => "merged",
        PrState::Closed => "closed",
    };
    let keep = format!("git branch kept/{id}-{} {c}", &c[..12]);
    let close = format!("shipmaster close <queue file> <project> {id} --pr={n}");
    if x == h {
        let next = match pr.state() {
            PrState::Open => return None,
            PrState::Merged => format!(
                "if you want the change in a new item, keep it with {keep}; then remove the item's worktree and end the item with {close}; never run shipcraft pr on {branch} now: it would open a second PR"
            ),
            PrState::Closed => format!(
                "reopen PR #{n} and run shipmaster run again, which pushes the change; or keep it with {keep}"
            ),
        };
        return Some(Refusal::new(
            "shipmaster",
            &format!(
                "PR #{n} is {state} at {} and does not hold the change",
                h.as_str()
            ),
            &format!(
                "the change is commit {c} on {branch}; this run read the PR before any push, and pushed nothing"
            ),
            &next,
        ));
    }
    if x.as_str() == c {
        return None;
    }
    let x = x.as_str();
    Some(Refusal::new(
        "shipmaster",
        &format!("PR #{n} is {state} at {x}, not at the change"),
        &format!(
            "the change is commit {c} on {branch}; this run pushed nothing, and cannot tell whether {x} holds the change"
        ),
        &format!(
            "look at what is on PR #{n}; if the change is not there, keep it with {keep} and put the two together by hand; once PR #{n} is merged, remove the item's worktree and end the item with {close}; do not run shipcraft pr on {branch} now: it can overwrite {x} or open a second PR"
        ),
    ))
}

/// Why the steps after `shipcraft pr` stopped before the wait.
enum Stop {
    /// Shipcraft's refusal is the run's refusal, unchanged.
    Shipcraft(Refusal),
    /// orq's own refusal: Shipcraft's, if any, is quoted before it.
    Orq(Refusal),
    /// A refusal the hosting port returned, unchanged.
    Hosting(Refusal),
    /// A CI failure or a Blocking review that the fix hook acts on (item 015).
    Round(Box<Round>),
    /// The replay alone reached a cap of this run (item 020): no status was read.
    Replayed(Box<Replayed>),
    /// Item 136: every failed check is a job GitHub gave no runner: the `no runner at` line,
    /// printed after Shipcraft's quote, and the refusal. Item 137 reruns them.
    NoRunner(Box<Lost>),
    /// Item 136: read the statuses, the checks and the runs again after one poll; the run
    /// that has not ended, if any.
    Again(Option<u64>),
    /// Item 136: run `shipcraft pr` again at this head, which waits for what is to come.
    GoOn,
}

/// Item 136's judgement of lost runners, for item 137's rerun.
struct Lost {
    /// The `no runner at` line.
    line: String,
    /// Item 136's refusal.
    refusal: Refusal,
    /// Each lost run and the attempt judged, in order.
    runs: Vec<(u64, u32)>,
    number: u64,
}

/// Item 136's Next for `Lost`, with these runs.
fn lost_next(runs: &[u64]) -> String {
    let reruns = runs
        .iter()
        .map(|run| format!("gh run rerun {run} --failed"))
        .collect::<Vec<_>>()
        .join(" && ");
    format!(
        "run {reruns}, wait until the rerun ends, then run shipmaster run again: once the checks are green it runs shipcraft pr for the review and goes on"
    )
}

/// The replay cap (item 020): the reason whose journal count reached this run's cap.
struct Replayed {
    reason: FixReason,
    /// The journal's count for that reason.
    count: u8,
    cap: u8,
    number: u64,
    /// The PR's url, safe to show.
    url: String,
    /// The live head.
    head: Sha,
}

/// `<n> <one>` or `<n> <many>`: the singular at 1 (item 020 choice 2).
fn counted(n: u8, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Item 020: the notice to the run's notifier, if any, and its one progress line. Its result
/// changes nothing else.
fn notify(
    rows: &dyn Rows,
    kind: NoticeKind,
    item: &str,
    number: u64,
    url: &str,
    head: Sha,
    progress: &mut dyn FnMut(&RunEvent),
) {
    let Some(notifier) = rows.notifier() else {
        return;
    };
    let notice = Notice::new(kind, item, number, &safe(url), head);
    match notifier.notify(&notice) {
        Ok(()) => progress(&RunEvent::Line(format!(
            "shipmaster: notified: {}",
            kind.name()
        ))),
        Err(error) => {
            let why = match error {
                ToolError::Failed { detail, .. }
                | ToolError::TimedOut { detail, .. }
                | ToolError::Cancelled { detail, .. } => detail,
                ToolError::Missing { program } => {
                    format!("shipmaster run starts {program} and could not find it")
                }
                ToolError::Refused(refusal) => {
                    refusal.text().lines().next().unwrap_or_default().to_owned()
                }
            };
            progress(&RunEvent::Line(format!(
                "shipmaster: notify failed: {}",
                safe(&why)
            )));
        }
    }
}

/// Item 118: what step 6 read, for the recheck judgement.
struct StepSix<'c> {
    statuses: &'c [CommitStatus],
    ci: Option<&'c CommitStatus>,
    n: u64,
    /// The PR's url, safe to show.
    url: &'c str,
}

/// What steps 4 to 6 read and judge, after `shipcraft pr` ended.
struct Judge<'j> {
    hosting: &'j dyn Hosting,
    /// Item 157: the item, for the Next line of a PR in the wrong state.
    id: &'j str,
    /// The base whose config gives the CI mode (item 118).
    base: &'j str,
    branch: &'j str,
    head: Sha,
    /// Shipcraft's refusal, when `shipcraft pr` refused.
    refused: Option<&'j Refusal>,
    /// Item 136: the wait between two reads of a run that has not ended.
    clock: &'j dyn Clock,
    poll: Duration,
    /// Item 136: no `shipcraft pr` of this run judged this head yet (a resumed PR).
    resumed: bool,
    /// Item 136: this run went on with `shipcraft pr` at this head already.
    continued: bool,
}
impl Judge<'_> {
    /// Item 136: whether a read with nothing failed may go on with `shipcraft pr`: once a
    /// head, on a resumed PR or after a new read.
    fn may_go_on(&self, reads: u8) -> bool {
        !self.continued && (self.resumed || reads > 1)
    }

    /// Item 136: the judgement of failed checks that each name an Actions run. `None` is
    /// today's round.
    fn runner_loss(
        &self,
        checks: &[CheckRun],
        failed: &[String],
        n: u64,
        fixes: &mut dyn Fixes,
        reads: u8,
    ) -> Option<Stop> {
        let mut order: Vec<u64> = vec![];
        for check in checks {
            let run = check.run()?;
            if !order.contains(&run) {
                order.push(run);
            }
        }
        let h = self.head.as_str();
        let (mut lost, mut running) = (vec![], None);
        for &run in &order {
            let mut names: Vec<&str> = vec![];
            for check in checks.iter().filter(|c| c.run() == Some(run)) {
                if !names.contains(&check.name()) {
                    names.push(check.name());
                }
            }
            let attempt = fixes.attempt(run)?.ok()?;
            match no_runner(&attempt, self.head, &names) {
                RunnerLoss::Lost(jobs) => lost.push((
                    (run, attempt.attempt()),
                    format!(
                        "{} (run {run}, attempt {})",
                        jobs.iter().map(|j| safe(j)).collect::<Vec<_>>().join(", "),
                        attempt.attempt()
                    ),
                )),
                RunnerLoss::Running => {
                    running.get_or_insert(run);
                }
                RunnerLoss::Passed => {}
                _ => return None,
            }
        }
        if lost.len() == order.len() {
            let jobs = lost.iter().map(|(_, j)| j.as_str()).collect::<Vec<_>>();
            let jobs = jobs.join("; ");
            let runs: Vec<(u64, u32)> = lost.iter().map(|(run, _)| *run).collect();
            let next = lost_next(&runs.iter().map(|(run, _)| *run).collect::<Vec<_>>());
            return Some(Stop::NoRunner(Box::new(Lost {
                line: format!(
                    "shipmaster: no runner at {h}: {jobs}; no fix session and no CI round"
                ),
                refusal: Refusal::new(
                    "shipmaster",
                    &format!("GitHub gave no runner to {jobs} on PR #{n}"),
                    &format!(
                        "GitHub ended each job above with no runner and no step, and no other job failed on its own at {h}; there is nothing in the code to fix, so shipmaster started no fix session and counted no CI round"
                    ),
                    &next,
                ),
                runs,
                number: n,
            })));
        }
        if reads < READS {
            return Some(Stop::Again(running));
        }
        let run = running?;
        Some(self.orq(
            &format!("Actions run {run} has not ended at {h} on PR #{n}"),
            &format!(
                "{} failed, and GitHub gives the run no conclusion yet, so shipmaster cannot tell a failed test from a job with no runner; it started no fix session and counted no CI round",
                failed.join(", ")
            ),
            &format!("wait until the run ends (gh run watch {run}), then run shipmaster run again"),
        ))
    }

    fn orq(&self, what: &str, why: &str, next: &str) -> Stop {
        Stop::Orq(Refusal::new("shipmaster", what, why, next))
    }
    fn port(&self, error: ToolError) -> Stop {
        match error {
            ToolError::Refused(refusal) => Stop::Hosting(refusal),
            error => Stop::Orq(port_refusal(error, &pr_next(self.branch))),
        }
    }
    /// Shipcraft's refusal when there is one, else orq's "no result" refusal.
    fn no_result(&self, n: u64, layer: &str, status: Option<&CommitStatus>) -> Stop {
        if let Some(refusal) = self.refused {
            return Stop::Shipcraft(refusal.clone());
        }
        let (head, branch) = (self.head.as_str(), self.branch);
        let state = if status.is_some() {
            "pending"
        } else {
            "missing"
        };
        self.orq(
            &format!("no {layer} result on PR #{n} at {head}"),
            &format!(
                "shipcraft pr exited 0, but {layer} is {state} at {head} (shipmaster 0.1 needs that layer to run on this machine)"
            ),
            &pr_next(branch),
        )
    }

    /// Item 118, choice 7: the judgement in recheck mode. `Ok` is the `ci passed` line's
    /// suffix, with `shipcraft/ci` success and every named check green.
    fn recheck(
        &self,
        names: &[String],
        at: &StepSix<'_>,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        reads: u8,
    ) -> Result<String, Stop> {
        let (head, branch, n, url) = (self.head, self.branch, at.n, at.url);
        let h = head.as_str();
        let failed_ci = Report::Ci {
            sha: head,
            passed: false,
        };
        let ci_state = at.ci.map(CommitStatus::state);
        if let Some(state @ (StatusState::Failure | StatusState::Error)) = ci_state {
            tracked.report(failed_ci);
            let state = if state == StatusState::Error {
                "error"
            } else {
                "failure"
            };
            let description = at.ci.map(|s| safe(s.description())).unwrap_or_default();
            return Err(self.orq(
                &format!("GitHub's shipcraft/ci re-check did not pass on PR #{n}"),
                &format!(
                    "shipcraft/ci is {state} at {h}: {description}; with [execution] suite_checks it re-checks the PR's commits (locks, sealed files), which a fix session does not change"
                ),
                &format!(
                    "read the GitHub Actions run that posted shipcraft/ci at {h} (gh run list --commit {h}), fix what it reports on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            ));
        }
        let Some(fixes) = rows.fixes() else {
            return Ok(String::new());
        };
        let (mut words, mut failed, mut runs) = (vec![], vec![], vec![]);
        for name in names {
            let checks = fixes.check_runs(head, name).map_err(|e| self.port(e))?;
            let mut states: Vec<StatusState> = checks.iter().map(CheckRun::state).collect();
            states.extend(
                at.statuses
                    .iter()
                    .filter(|s| s.context() == name)
                    .map(CommitStatus::state),
            );
            let word = if states
                .iter()
                .any(|s| matches!(s, StatusState::Failure | StatusState::Error))
            {
                failed.push(safe(name));
                runs.extend(
                    checks
                        .into_iter()
                        .filter(|c| c.state() == StatusState::Failure),
                );
                // A failed commit status of this name is a failed check with no Actions run.
                runs.extend(
                    at.statuses
                        .iter()
                        .filter(|s| s.context() == name)
                        .filter(|s| matches!(s.state(), StatusState::Failure | StatusState::Error))
                        .map(|s| CheckRun::new(name, s.state(), None, url)),
                );
                "failed"
            } else if states.contains(&StatusState::Pending) {
                "pending"
            } else if states.is_empty() {
                "missing"
            } else {
                "green"
            };
            words.push(format!("{} {word}", safe(name)));
        }
        if !failed.is_empty() {
            // Item 136: a job GitHub gave no runner is not a failure of the code.
            if let Some(stop) = self.runner_loss(&runs, &failed, n, fixes, reads) {
                return Err(stop);
            }
            tracked.report(failed_ci);
            let status = CommitStatus::new(
                &failed[0],
                StatusState::Failure,
                &format!("GitHub check {} failed", failed.join(", ")),
            );
            return Err(Stop::Round(Box::new(Round {
                reason: FixReason::Ci,
                status,
                head,
                number: n,
                url: url.to_owned(),
                record: None,
                github: Some(runs),
            })));
        }
        if ci_state == Some(StatusState::Success) && words.iter().all(|w| w.ends_with(" green")) {
            return Ok(words.iter().map(|w| format!("; {w}")).collect());
        }
        // Item 136: nothing failed and something is to come: `shipcraft pr` waits for it.
        if self.may_go_on(reads) {
            return Err(Stop::GoOn);
        }
        tracked.report(failed_ci);
        let ci_word = match ci_state {
            Some(StatusState::Success) => "success",
            Some(_) => "pending",
            None => "no status",
        };
        Err(self.orq(
            &format!("GitHub CI was not green at {h} on PR #{n}"),
            &format!(
                "shipcraft/ci {ci_word}, {}; shipmaster counts a check that is not green after shipcraft pr as a CI failure, and starts a fix session only for a failed one",
                words.join(", ")
            ),
            &format!(
                "check the checks of PR #{n} on {url}, then run shipcraft pr on {branch} again (it waits up to [execution] ci_timeout) and merge it yourself with shipcraft merge {n}"
            ),
        ))
    }

    /// Step 4: the PR of the branch; none is a refusal.
    fn pull_request(&self) -> Result<PullRequest, Stop> {
        let branch = self.branch;
        let Some(pr) = self
            .hosting
            .pull_request(branch)
            .map_err(|e| self.port(e))?
        else {
            if let Some(refusal) = self.refused {
                return Err(Stop::Shipcraft(refusal.clone()));
            }
            return Err(self.orq(
                &format!("no PR for {branch} after shipcraft pr"),
                &format!("shipcraft pr exited 0, and gh pr view {branch} found no PR"),
                &pr_next(branch),
            ));
        };
        Ok(pr)
    }

    /// Steps 5 and 6 on the PR of the branch. `Ok` is the open PR to wait on.
    fn found(
        &self,
        pr: PullRequest,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PullRequest, Stop> {
        let (branch, head) = (self.branch, self.head);
        let h = head.as_str();
        let next = pr_next(branch);
        let n = pr.number();
        let url = safe(pr.url());

        // 5. Open, at the commit whose lock closed.
        let state = match pr.state() {
            PrState::Open => None,
            PrState::Closed => Some("closed"),
            PrState::Merged => Some("merged"),
        };
        if let Some(state) = state {
            return Err(self.orq(
                &format!("PR #{n} for {branch} is {state}, not open"),
                "shipmaster waits for the merge only on an open PR whose CI and review it read",
                &state_next(self.id, branch, &pr, head),
            ));
        }
        if pr.head() != head {
            return Err(self.orq(
                &format!(
                    "PR #{n} head {} is not HEAD {h} of {branch}",
                    pr.head().as_str()
                ),
                "shipmaster reads CI and review only for the commit whose lock closed",
                &state_next(self.id, branch, &pr, head),
            ));
        }
        // Item 015 choice 13: the rounds rebuilt from the journal, once, before this head.
        // Item 062: the journal's count of each reason, the peak over an uncapped replay.
        let peaks = rows
            .fixes()
            .map_or(tracked.rounds(), |fixes| fixes.replay(tracked, head));
        tracked.report(Report::Head(head));
        progress(&RunEvent::PrRead {
            number: n,
            url: url.to_string(),
            head,
        });

        // Item 020: the replay alone reached this run's cap; no status is read.
        if rows.fixes().is_some() && tracked.state() == State::Waiting {
            let (caps, rounds) = (rows.caps(), tracked.rounds());
            // The capped counts pick the reason; the peaks give `<k>` (item 062 choice 2).
            let (reason, count, cap) = if rounds.ci_failures >= caps.ci {
                (
                    FixReason::Ci,
                    peaks.ci_failures.max(rounds.ci_failures),
                    caps.ci,
                )
            } else {
                (
                    FixReason::Review,
                    peaks.review.max(rounds.review),
                    caps.review,
                )
            };
            return Err(Stop::Replayed(Box::new(Replayed {
                reason,
                count,
                cap,
                number: n,
                url,
                head,
            })));
        }

        // 6. The statuses at the head: each one's own state is the fact (choice 5). Item 136:
        // up to `READS` reads, one poll apart, while a failed check's run has not ended.
        let (mut reads, mut mode) = (0, None);
        let (statuses, suffix) = loop {
            reads += 1;
            let statuses = self.hosting.statuses(&head).map_err(|e| self.port(e))?;
            // Item 118: the base's CI mode; in recheck mode, the named checks first.
            let mode = match (&mode, rows.fixes()) {
                (Some(mode), _) => mode,
                (None, Some(fixes)) => {
                    mode.insert(fixes.ci_mode(self.base).map_err(|e| self.port(e))?)
                }
                (None, None) => mode.insert(CiMode::Status),
            };
            let CiMode::Recheck(names) = mode else {
                break (statuses, String::new());
            };
            let first = |context: &str| statuses.iter().find(|s| s.context() == context);
            let at = StepSix {
                statuses: &statuses,
                ci: first("shipcraft/ci"),
                n,
                url: &url,
            };
            match self.recheck(names, &at, tracked, rows, reads) {
                Ok(suffix) => break (statuses, suffix),
                Err(Stop::Again(running)) => {
                    if let Some(run) = running {
                        progress(&RunEvent::Line(format!(
                            "shipmaster: run {run} has not ended at {h}; reading it again in {} s",
                            self.poll.as_secs()
                        )));
                    }
                    self.clock.sleep(self.poll);
                }
                Err(stop) => return Err(stop),
            }
        };
        let first = |context: &str| statuses.iter().find(|s| s.context() == context);
        let (ci, review) = (first("shipcraft/ci"), first("shipcraft/review"));
        let round = |status: Option<&CommitStatus>, reason, record| {
            Stop::Round(Box::new(Round {
                reason,
                status: status
                    .cloned()
                    .unwrap_or_else(|| CommitStatus::new("", StatusState::Failure, "")),
                head,
                number: n,
                url: url.clone(),
                record,
                github: None,
            }))
        };
        // Item 136: CI passed and the review is missing, or approved on a refused PR:
        // `shipcraft pr` again, once; the pass is not reported, so a later failure counts.
        let review_state = review.map(CommitStatus::state);
        let go_on = self.may_go_on(reads)
            && match review_state {
                None => true,
                Some(StatusState::Success) => self.refused.is_some(),
                Some(_) => false,
            };

        match ci.map(CommitStatus::state) {
            Some(StatusState::Failure) => {
                tracked.report(Report::Ci {
                    sha: head,
                    passed: false,
                });
                if rows.fixes().is_some() {
                    return Err(round(ci, FixReason::Ci, None));
                }
                let description = ci.map(|s| safe(s.description())).unwrap_or_default();
                return Err(self.orq(
                    &format!("shipcraft/ci did not pass on PR #{n}"),
                    &format!("shipcraft/ci is failure at {h}: {description}"),
                    &format!(
                        "read .git/shipcraft/output/ci.log (Shipcraft's CI log), fix the failure on {branch} as AGENTS.md says (a behavior fix takes a new RED and GREEN), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}; shipmaster run does not run fix rounds yet"
                    ),
                ));
            }
            Some(StatusState::Error) => {
                // Item 015 choice 4: an error opens a CI round only on a red suite's record.
                if let Some(fixes) = rows.fixes() {
                    let record = fixes
                        .ci_record(branch, head)
                        .map_err(|e| Stop::Orq(port_refusal(e, &next)))?;
                    if let Some(record) = record.filter(CiRecord::red_suite) {
                        tracked.report(Report::Ci {
                            sha: head,
                            passed: false,
                        });
                        return Err(round(ci, FixReason::Ci, Some(record)));
                    }
                }
                let description = ci.map(|s| safe(s.description())).unwrap_or_default();
                return Err(self.orq(
                    &format!("shipcraft/ci ended in error on PR #{n}"),
                    &format!("shipcraft/ci is error at {h}: {description}"),
                    &format!(
                        "read .git/shipcraft/output/ci.log, fix what made CI refuse, then run shipcraft pr on {branch} again and merge it yourself with shipcraft merge {n}; shipmaster run does not run fix rounds yet"
                    ),
                ));
            }
            Some(StatusState::Success) => {
                if !go_on {
                    tracked.report(Report::Ci {
                        sha: head,
                        passed: true,
                    });
                }
                let description = ci.map(|s| safe(s.description())).unwrap_or_default();
                progress(&RunEvent::Line(format!(
                    "shipmaster: ci passed at {h}: {description}{suffix}"
                )));
                if go_on {
                    return Err(Stop::GoOn);
                }
            }
            Some(StatusState::Pending) | None => {
                return Err(self.no_result(n, "shipcraft/ci", ci));
            }
        }

        match review_state {
            Some(StatusState::Failure) => {
                tracked.report(Report::Review {
                    sha: head,
                    approved: false,
                });
                if rows.fixes().is_some() {
                    return Err(round(review, FixReason::Review, None));
                }
                let description = review.map(|s| safe(s.description())).unwrap_or_default();
                Err(self.orq(
                    &format!("shipcraft/review did not approve PR #{n}"),
                    &format!("shipcraft/review is failure at {h}: {description}"),
                    &format!(
                        "read the review on {url} and start a review round on {branch} as AGENTS.md says (only Blocking findings open one: a new RED, then a GREEN), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}; shipmaster run does not run review rounds yet"
                    ),
                ))
            }
            Some(StatusState::Error) => {
                let description = review.map(|s| safe(s.description())).unwrap_or_default();
                Err(self.orq(
                    &format!("shipcraft/review ended in error on PR #{n}"),
                    &format!("shipcraft/review is error at {h}: {description}"),
                    &format!(
                        "run shipcraft pr on {branch} again (Shipcraft runs the review again); if it errors again, change the reviewer or the timeout as Shipcraft says, then merge it yourself with shipcraft merge {n}; shipmaster run does not run review rounds yet"
                    ),
                ))
            }
            Some(StatusState::Success) => {
                let description = review.map(|s| safe(s.description())).unwrap_or_default();
                progress(&RunEvent::Line(format!(
                    "shipmaster: review approved at {h}: {description}"
                )));
                if let Some(refusal) = self.refused {
                    // Never reported: the item does not reach merge on a refused PR.
                    return Err(Stop::Shipcraft(refusal.clone()));
                }
                tracked.report(Report::Review {
                    sha: head,
                    approved: true,
                });
                Ok(pr)
            }
            Some(StatusState::Pending) | None => Err(self.no_result(n, "shipcraft/review", review)),
        }
    }
}

/// `orq run` without `--dry-run`: the RED, the GREEN, `shipcraft pr`, the facts and the
/// merge wait, in the order under Behavior. `timeout` applies to each session; `poll` is
/// the sleep between two reads of the wait. `progress` gets each line, without a newline.
pub fn run_pr(
    project: &str,
    item: &str,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &PrPorts<'_>,
    progress: &mut dyn FnMut(&str),
) -> Result<PrRun, Refusal> {
    let progress = &mut |event: &RunEvent| progress(&event.to_string());
    let run = ports.green.run;
    let plan = dry_run(project, item, run.shipcraft, run.items)?;
    behavior_lane(
        Begin::fresh(plan),
        base,
        timeout,
        poll,
        ports,
        &mut NoRows,
        progress,
    )
}

/// `run_pr` from the plan `dry_run` gave: item 007's steps, then the PR stage with item 009's
/// title and body.
fn behavior_lane(
    begin: Begin,
    base: &str,
    timeout: Duration,
    poll: Duration,
    ports: &PrPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<PrRun, Refusal> {
    // 1. Item 007's steps, up to the closed lock.
    let done = green_steps(begin, base, timeout, ports.green, rows, progress)?;
    behavior_pr(done, base, poll, ports, rows, progress)
}

/// Item 009's title and body of the behavior lane's PR (choices 2 and 3).
fn behavior_text(spec: &ItemSpec, branch: &str) -> (String, String) {
    let id = spec.id();
    let title = format!("feat: item {id}, {}", spec.title());
    let body = format!(
        "Item {id}: {}\n\nItem file: {}\nOpened by shipmaster run on {branch}. shipmaster never merges; the owner does (ADR-009).\n",
        spec.title(),
        spec.path().unwrap_or_default()
    );
    (title, body)
}

/// The behavior lane's PR stage after the closed lock (item 009 steps 2 to 7).
fn behavior_pr(
    done: GreenDone,
    base: &str,
    poll: Duration,
    ports: &PrPorts<'_>,
    rows: &mut dyn Rows,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<PrRun, Refusal> {
    let GreenDone {
        plan,
        branch,
        lock,
        mut tracked,
    } = done;
    let spec = plan.item();
    let id = spec.id();

    // 3's title and body (choices 2 and 3).
    let (title, body) = behavior_text(spec, &branch);
    let stage = PrStage {
        ports,
        base,
        branch: &branch,
        id,
        poll,
        lock: Some(&lock),
        after_fix: None,
        text: (&title, &body),
        after_change: false,
        expect: Default::default(),
    };
    let done = stage.run(&title, &body, &mut tracked, rows, progress)?;
    Ok(PrRun {
        item: spec.clone(),
        branch: branch.clone(),
        lock,
        number: done.number,
        url: done.url,
        head: done.head,
        merge_commit: done.merge_commit,
    })
}

/// What the PR stage leaves: the merged PR.
struct PrDone {
    number: u64,
    url: String,
    head: Sha,
    merge_commit: Sha,
}

/// Item 009's steps 2 to 7, on either lane: the head, `shipcraft pr` with the caller's title
/// and body, the PR and its statuses, and the wait, ending with `orq: done: item <id>`.
struct PrStage<'s> {
    ports: &'s PrPorts<'s>,
    base: &'s str,
    branch: &'s str,
    id: &'s str,
    poll: Duration,
    /// The lock a fix's start row names (item 015): the closed lock on the behavior lane.
    lock: Option<&'s str>,
    /// Item 015 choice 13, a resume after a fix commit: HEAD, read already, and the head the
    /// fix judged.
    after_fix: Option<(Sha, Sha)>,
    /// Item 147: the title and body of `shipcraft pr`, for a change from the wait.
    text: (&'s str, &'s str),
    /// Item 147: the fix of `after_fix` is a change.
    after_change: bool,
    /// Item 147: after a change, the PR that `shipcraft pr` must leave.
    expect: std::cell::Cell<Option<u64>>,
}
impl PrStage<'_> {
    fn run(
        &self,
        title: &str,
        body: &str,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PrDone, Refusal> {
        let head = self.head()?;
        self.pr_steps(title, body, head, false, tracked, rows, progress)
    }

    /// Step 2: the commit the green fact names.
    fn head(&self) -> Result<Sha, Refusal> {
        let branch = self.branch;
        let after = Stage::AfterBranch {
            base: self.base,
            branch,
        };
        let text = self.ports.green.history.head().map_err(|e| after.tool(e))?;
        Sha::parse(&text).ok_or_else(|| {
            after.refuse(
                &format!("HEAD of {branch} is not a commit id: {text}"),
                "shipmaster reads CI and review only for a full commit id",
                "",
            )
        })
    }

    /// Item 013 choice 9: the PR stage of a resumed item. HEAD, then the branch's PR, read
    /// once: no PR runs steps 3 to 7; an open PR runs steps 5 to 7 with it; a PR merged at
    /// HEAD ends at once with its merge commit, or waits for it; any other state is step 5's
    /// refusal.
    fn resume(
        &self,
        title: &str,
        body: &str,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PrDone, Refusal> {
        let (head, fixed) = match self.after_fix {
            Some((head, fixed)) => (head, Some(fixed)),
            None => (self.head()?, None),
        };
        let judge = Judge {
            hosting: self.ports.hosting,
            id: self.id,
            base: self.base,
            branch: self.branch,
            head,
            refused: None,
            clock: self.ports.clock,
            poll: self.poll,
            resumed: true,
            continued: false,
        };
        let found = match self.ports.hosting.pull_request(self.branch) {
            Ok(found) => found,
            Err(error) => return Err(stopped(judge.port(error))),
        };
        let Some(pr) = found else {
            return self.pr_steps(title, body, head, false, tracked, rows, progress);
        };
        // Item 147: after a change, a PR that cannot take it refuses with no push.
        if let (true, Some(fixed)) = (self.after_change, fixed)
            && let Some(refusal) = change_moved(self.id, self.branch, &pr, fixed, head)
        {
            return Err(refusal);
        }
        // Item 147: once a change exists, every `shipcraft pr` of this run, the fix rounds'
        // included, must leave this open PR: pushed already (a good change row) or not yet.
        if pr.state() == PrState::Open
            && (self.after_change || rows.fixes().is_some_and(|f| f.changed()))
        {
            self.expect.set(Some(pr.number()));
        }
        // Item 015 choice 13: the PR still at the head the fix judged; the fix is not pushed.
        if pr.state() == PrState::Open && fixed == Some(pr.head()) {
            return self.pr_steps(title, body, head, false, tracked, rows, progress);
        }
        if let Some(done) = merged_at(&pr, head) {
            done.announce(self.id, progress);
            return Ok(done);
        }
        let open = match (pr.state(), pr.merge_commit()) {
            // Merged with no merge commit yet: the wait reads it again (step 7).
            (PrState::Merged, None) if pr.head() == head => pr,
            _ => match judge.found(pr, tracked, rows, progress) {
                Ok(open) => open,
                Err(Stop::Round(round)) => {
                    self.round(&round, tracked, rows, progress)?;
                    let head = self.head()?;
                    return self.pr_steps(title, body, head, false, tracked, rows, progress);
                }
                // Item 136: what is to come, `shipcraft pr` waits for, once at this head.
                Err(Stop::GoOn) => {
                    return self.pr_steps(title, body, head, true, tracked, rows, progress);
                }
                Err(Stop::NoRunner(lost)) => {
                    let at = Judged {
                        head,
                        refused: None,
                    };
                    return self.rerun_lost(title, body, at, lost, tracked, rows, progress);
                }
                Err(Stop::Replayed(replayed)) => {
                    return Err(self.replayed(&replayed, rows, progress));
                }
                Err(stop) => return Err(stopped(stop)),
            },
        };
        self.wait(open, head, tracked, rows, progress)
    }

    /// Steps 3 to 7 at `head`: `shipcraft pr`, the facts and the wait. After a good fix
    /// (item 015), steps 2 to 7 again at the new HEAD. `continued`: this run went on with
    /// `shipcraft pr` at `head` already (item 136).
    #[allow(clippy::too_many_arguments)]
    fn pr_steps(
        &self,
        title: &str,
        body: &str,
        head: Sha,
        continued: bool,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PrDone, Refusal> {
        let (ports, branch) = (self.ports, self.branch);
        let (mut head, mut continued) = (head, continued);
        loop {
            // 3. `shipcraft pr`, with orq's title and body.
            progress(&RunEvent::PrStarted {
                title: title.to_string(),
            });
            // Item 147: after a good change on the behavior lane, the body says so.
            let changed = self.lock.is_some() && rows.fixes().is_some_and(|f| f.changed());
            let sent = match changed {
                true => format!("{body}\n{CHANGE_BODY}\n"),
                false => body.to_owned(),
            };
            let refused = match ports.pr.pr(title, &sent) {
                Ok(()) => {
                    progress(&RunEvent::Line(
                        "shipmaster: shipcraft pr ended: exit 0".to_owned(),
                    ));
                    None
                }
                Err(ToolError::Refused(refusal)) => {
                    progress(&RunEvent::Line(
                        "shipmaster: shipcraft pr ended: refused".to_owned(),
                    ));
                    Some(refusal)
                }
                Err(error) => return Err(port_refusal(error, &pr_next(branch))),
            };

            // 4 to 6. The facts, never Shipcraft's words (choices 5 and 6).
            let judge = Judge {
                hosting: ports.hosting,
                id: self.id,
                base: self.base,
                branch,
                head,
                refused: refused.as_ref(),
                clock: ports.clock,
                poll: self.poll,
                resumed: false,
                continued,
            };
            let read = judge.pull_request().and_then(|pr| {
                self.same_pr(&pr, head)?;
                judge.found(pr, tracked, rows, progress)
            });
            let stop = match read {
                Ok(pr) => return self.wait(pr, head, tracked, rows, progress),
                Err(stop) => stop,
            };
            let quote = |progress: &mut dyn FnMut(&RunEvent)| {
                if let Some(shipcraft) = &refused {
                    progress(&RunEvent::Line(
                        "shipmaster: shipcraft pr refused:".to_owned(),
                    ));
                    for line in shipcraft.text().lines() {
                        progress(&RunEvent::Line(shown_line(line)));
                    }
                }
            };
            match stop {
                // Item 136: a `shipcraft pr` this run went on with is quoted when it refuses.
                Stop::Shipcraft(refusal) if continued => {
                    quote(progress);
                    return Err(refusal);
                }
                Stop::Shipcraft(refusal) | Stop::Hosting(refusal) => return Err(refusal),
                Stop::NoRunner(lost) => {
                    quote(progress);
                    let at = Judged {
                        head,
                        refused: refused.as_ref(),
                    };
                    return self.rerun_lost(title, body, at, lost, tracked, rows, progress);
                }
                Stop::GoOn => {
                    quote(progress);
                    continued = true;
                }
                stop @ Stop::Again(_) => {
                    quote(progress);
                    return Err(stopped(stop));
                }
                Stop::Orq(refusal) => {
                    quote(progress);
                    return Err(refusal);
                }
                Stop::Replayed(replayed) => {
                    let refusal = self.replayed(&replayed, rows, progress);
                    quote(progress);
                    return Err(refusal);
                }
                Stop::Round(round) => {
                    quote(progress);
                    self.round(&round, tracked, rows, progress)?;
                    // 2. HEAD again, after the fix.
                    head = self.head()?;
                    continued = false;
                }
            }
        }
    }

    /// Item 015: the round's line, then the cap refusal in state waiting, else the fix round.
    fn round(
        &self,
        round: &Round,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Sha, Refusal> {
        let (rounds, caps) = (tracked.rounds(), rows.caps());
        let (r, cap, line, kind) = match round.reason {
            FixReason::Review => (
                rounds.review,
                caps.review,
                "review requested changes",
                NoticeKind::ReviewCap,
            ),
            _ => (rounds.ci_failures, caps.ci, "ci failed", NoticeKind::CiCap),
        };
        let description = safe(round.status.description());
        progress(&RunEvent::Line(format!(
            "shipmaster: {line} at {}: {description} (round {r} of {cap})",
            round.head.as_str()
        )));
        // Item 150: a note passes the cap once, for one session.
        let noted = rows.fixes().is_some_and(|fixes| fixes.noted());
        if tracked.state() == State::Waiting && !noted {
            let (n, url) = (round.number, &round.url);
            notify(&*rows, kind, self.id, n, url, round.head, progress);
            return Err(self.cap(round, &description, r));
        }
        let Some(fixes) = rows.fixes() else {
            return Err(self.cap(round, &description, cap));
        };
        let at = RoundAt {
            base: self.base,
            branch: self.branch,
            lock: self.lock,
            round: r,
        };
        let new = fixes.round(round, &at, progress)?;
        if noted {
            // Item 150: the counts come from the journal again, the note's row included.
            fixes.replay_again();
            tracked.restart_pr();
        }
        Ok(new)
    }

    /// The cap refusal (item 015): the item waits for a person. `cap`: the count it names.
    fn cap(&self, round: &Round, description: &str, cap: u8) -> Refusal {
        let (id, branch, n, url) = (self.id, self.branch, round.number, &round.url);
        let h = round.head.as_str();
        if let Some(checks) = &round.github {
            let first = checks.iter().find_map(CheckRun::run);
            let log = match (first, checks.first()) {
                (Some(run), _) => format!("gh run view {run} --log-failed"),
                (None, Some(check)) => safe(check.url()),
                (None, None) => url.clone(),
            };
            return Refusal::new(
                "shipmaster",
                &format!(
                    "item {id} reached its CI round cap on PR #{n} ({} in a row)",
                    counted(cap, "failure", "failures")
                ),
                &format!(
                    "{description} at {h}; shipmaster starts no fix session past the cap, and the item waits for a person"
                ),
                &format!(
                    "read the failed check's log on GitHub ({log}) and fix the failure on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            );
        }
        match round.reason {
            FixReason::Review => Refusal::new(
                "shipmaster",
                &format!(
                    "item {id} reached its review round cap on PR #{n} ({})",
                    counted(cap, "review", "reviews") + " with Blocking findings"
                ),
                &format!(
                    "shipcraft/review is failure at {h}: {description}; shipmaster starts no fix session past the cap, and the item waits for a person"
                ),
                &format!(
                    "read the review on {url} and start a review round on {branch} as AGENTS.md says (a new RED, then a GREEN), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            ),
            _ => {
                let state = if round.status.state() == StatusState::Error {
                    "error"
                } else {
                    "failure"
                };
                Refusal::new(
                    "shipmaster",
                    &format!(
                        "item {id} reached its CI round cap on PR #{n} ({} in a row)",
                        counted(cap, "failure", "failures")
                    ),
                    &format!(
                        "shipcraft/ci is {state} at {h}: {description}; shipmaster starts no fix session past the cap, and the item waits for a person"
                    ),
                    &format!(
                        "read Shipcraft's CI log (shipcraft/output/ci.log in this checkout's git dir) and fix the failure on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                    ),
                )
            }
        }
    }

    /// Item 020: the replay cap's notice and refusal; the item waits for a person.
    fn replayed(
        &self,
        replayed: &Replayed,
        rows: &dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Refusal {
        let Replayed {
            reason,
            count: k,
            cap,
            number: n,
            ref url,
            head,
        } = *replayed;
        let (id, branch, h) = (self.id, self.branch, head.as_str());
        let kind = match reason {
            FixReason::Review => NoticeKind::ReviewCap,
            _ => NoticeKind::CiCap,
        };
        notify(rows, kind, id, n, url, head, progress);
        match reason {
            FixReason::Review => Refusal::new(
                "shipmaster",
                &format!(
                    "item {id} reached its review round cap on PR #{n} ({} with Blocking findings)",
                    counted(k, "review", "reviews")
                ),
                &format!(
                    "the journal's fix rows already count {k} for review and this run's review cap is {cap}, so shipmaster read no status at {h} and starts no fix session; the item waits for a person"
                ),
                &format!(
                    "run shipmaster run again with --review-cap above {k} (shipmaster then reads the statuses at {h} and starts a fix round only if one fails), or check shipcraft/ci and shipcraft/review at {h} yourself, start a review round on {branch} as AGENTS.md says (a new RED, then a GREEN), then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            ),
            _ => Refusal::new(
                "shipmaster",
                &format!(
                    "item {id} reached its CI round cap on PR #{n} ({} in a row)",
                    counted(k, "failure", "failures")
                ),
                &format!(
                    "the journal's fix rows already count {k} for CI and this run's CI cap is {cap}, so shipmaster read no status at {h} and starts no fix session; the item waits for a person"
                ),
                &format!(
                    "run shipmaster run again with --ci-cap above {k} (shipmaster then reads the statuses at {h} and starts a fix round only if one fails), or check shipcraft/ci and shipcraft/review at {h} yourself, fix any failure on {branch} as AGENTS.md says, then run shipcraft pr on {branch} and merge it yourself with shipcraft merge {n}"
                ),
            ),
        }
    }

    /// Item 147: after a change, `shipcraft pr` must leave the PR the run read before it.
    fn same_pr(&self, pr: &PullRequest, head: Sha) -> Result<(), Stop> {
        let Some(n) = self.expect.get().filter(|n| *n != pr.number()) else {
            return Ok(());
        };
        let (m, url, id) = (pr.number(), safe(pr.url()), self.id);
        Err(Stop::Orq(Refusal::new(
            "shipmaster",
            &format!("shipcraft pr opened PR #{m} for the change, not PR #{n}"),
            &format!(
                "PR #{n} was no longer open when shipcraft pr ran; the change is commit {} on {}",
                head.as_str(),
                self.branch
            ),
            &format!(
                "check PR #{m} on {url}: merge it yourself if you want the change, or close it; then remove the item's worktree and end the item with shipmaster close <queue file> <project> {id} --pr=<the PR that was merged>"
            ),
        )))
    }

    /// Step 7: the wait for the owner's merge (choice 10), then the last two lines. Item 147:
    /// a message opens a change round, and a round that left nothing waits again.
    fn wait(
        &self,
        pr: PullRequest,
        head: Sha,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<PrDone, Refusal> {
        let wait = Wait {
            hosting: self.ports.hosting,
            clock: self.ports.clock,
            poll: self.poll,
            branch: self.branch,
            id: self.id,
            head,
            number: pr.number(),
            url: safe(pr.url()),
        };
        // A merged PR with no merge commit yet opens no round before the waiting line.
        let mut open = pr.state() == PrState::Open && pr.head() == head;
        let merge_commit = loop {
            let message = match wait.wait(tracked, rows, open, progress)? {
                Waited::Merged(merge_commit) => break merge_commit,
                Waited::Message(message) => message,
            };
            if let Some(done) = self.change(&wait, message, tracked, rows, progress)? {
                return done;
            }
            // Item 151: after a round that left nothing, the waiting line and a read come
            // before the next message.
            open = false;
        };
        progress(&RunEvent::Line(format!(
            "shipmaster: merged {}",
            merge_commit.as_str()
        )));
        progress(&RunEvent::Line(format!(
            "shipmaster: done: item {}",
            self.id
        )));
        Ok(PrDone {
            number: wait.number,
            url: wait.url,
            head,
            merge_commit,
        })
    }
}

impl PrStage<'_> {
    /// Item 147: the change round `message` asks for at the wait's head. `None`: nothing was
    /// left, and the run waits again; `Some` is how the item ends.
    fn change(
        &self,
        wait: &Wait<'_>,
        message: PendingAnswer,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Option<Result<PrDone, Refusal>>, Refusal> {
        let (h, n, branch) = (wait.head, wait.number, self.branch);
        let Some(fixes) = rows.fixes() else {
            return Ok(None);
        };
        let at = ChangeAt {
            branch,
            head: h,
            number: n,
            lock: self.lock,
        };
        let c = match fixes.change(message, &at, progress)? {
            Changed::Nothing => return Ok(None),
            Changed::Good(c) => c,
        };
        // The counts come from the journal again, the change's row included (item 150).
        fixes.replay_again();
        tracked.restart_pr();
        let pr = self.ports.hosting.pull_request_number(n).map_err(|e| {
            port_refusal(
                e,
                &format!(
                    "run shipmaster run again: it reads PR #{n} again, and pushes the change {} only when that PR can still take it; do not run shipcraft pr on {branch} before that: it can open a second PR",
                    c.as_str()
                ),
            )
        })?;
        if let Some(refusal) = change_moved(self.id, branch, &pr, h, c) {
            return Err(refusal);
        }
        let (title, body) = self.text;
        Ok(Some(match (pr.state(), pr.merge_commit()) {
            (PrState::Open, _) => {
                self.expect.set(Some(pr.number()));
                self.pr_steps(title, body, c, false, tracked, rows, progress)
            }
            (PrState::Merged, Some(_)) => {
                let done = merged_at(&pr, c);
                done.ok_or_else(|| stopped(Stop::GoOn))
                    .inspect(|done| done.announce(self.id, progress))
            }
            (PrState::Merged, None) => self.wait(pr, c, tracked, rows, progress),
            // Closed at the change: today's refusal of a closed PR.
            _ => {
                let judge = Judge {
                    hosting: self.ports.hosting,
                    id: self.id,
                    base: self.base,
                    branch,
                    head: c,
                    refused: None,
                    clock: self.ports.clock,
                    poll: self.poll,
                    resumed: true,
                    continued: false,
                };
                match judge.found(pr, tracked, rows, progress) {
                    Ok(open) => self.wait(open, c, tracked, rows, progress),
                    Err(stop) => Err(stopped(stop)),
                }
            }
        }))
    }
}

/// How the wait ended, when it did not refuse.
enum Waited {
    Merged(Sha),
    /// Item 147: a message, with the checkout ready for its round.
    Message(PendingAnswer),
}

/// A stop of steps 4 to 6 when `shipcraft pr` did not run (a resumed PR stage): the refusal.
fn stopped(stop: Stop) -> Refusal {
    match stop {
        Stop::Shipcraft(refusal) | Stop::Orq(refusal) | Stop::Hosting(refusal) => refusal,
        // The callers act on a round or a replayed cap before this; none reaches here.
        Stop::Replayed(replayed) => Refusal::new(
            "shipmaster",
            &format!(
                "PR #{} reached a cap shipmaster did not report",
                replayed.number
            ),
            "shipmaster reports a replayed cap only through its PR stage",
            &pr_next(""),
        ),
        Stop::Round(round) => Refusal::new(
            "shipmaster",
            &format!("PR #{} has a round shipmaster did not run", round.number),
            "shipmaster acts on a CI failure or a Blocking review only through its fix hook",
            &pr_next(""),
        ),
        Stop::NoRunner(lost) => lost.refusal,
        // `found` reads again itself, and its callers go on with `shipcraft pr`.
        Stop::Again(_) | Stop::GoOn => Refusal::new(
            "shipmaster",
            "shipmaster did not go on with shipcraft pr",
            "shipmaster goes on with shipcraft pr only through its PR stage",
            &pr_next(""),
        ),
    }
}

/// Item 136: how many reads of a run that has not ended, at most.
const READS: u8 = 3;

/// How many failed reads in a row end the wait.
const FAILED_READS: u32 = 5;

/// Step 7: reads the PR until the owner merges it at the recorded head.
struct Wait<'w> {
    hosting: &'w dyn Hosting,
    clock: &'w dyn Clock,
    poll: Duration,
    branch: &'w str,
    /// The item's id, for a notice (item 020).
    id: &'w str,
    head: Sha,
    number: u64,
    url: String,
}
impl Wait<'_> {
    /// Item 147: the message the answers give now, when the checkout is ready for its round;
    /// else its `waits` line, once for each message (`said`).
    fn message(
        &self,
        rows: &mut dyn Rows,
        said: &mut Option<Timestamp>,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Option<PendingAnswer> {
        let fixes = rows.fixes()?;
        let message = fixes.message(progress)?;
        let Some(line) = fixes.not_ready(self.branch, self.head) else {
            return Some(message);
        };
        if *said != Some(message.at()) {
            *said = Some(message.at());
            progress(&RunEvent::Line(format!(
                "shipmaster: the change asked for waits: {line}"
            )));
        }
        None
    }

    /// `open`: the PR was just read open at the head, so a message is read before the line.
    fn wait(
        &self,
        tracked: &mut Item,
        rows: &mut dyn Rows,
        open: bool,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<Waited, Refusal> {
        let (n, url, h) = (self.number, &self.url, self.head.as_str());
        let next = format!(
            "PR #{n} stays open at {url}; merge it yourself with shipcraft merge {n} once you checked it; shipmaster run does not resume"
        );
        let mut said = None;
        if open && let Some(message) = self.message(rows, &mut said, progress) {
            return Ok(Waited::Message(message));
        }
        progress(&RunEvent::MergeWait {
            number: n,
            url: url.to_string(),
        });
        // Item 020: the wait's notice, then its limit's start by the wall clock.
        notify(
            rows,
            NoticeKind::MergeWait,
            self.id,
            n,
            url,
            self.head,
            progress,
        );
        let limit = rows
            .merge_wait()
            .map(|(minutes, wall)| (minutes, wall.now()));
        let mut failed = 0;
        loop {
            let read = self.hosting.pull_request_number(n);
            let timed_out = read.as_ref().is_err_and(ToolError::timed_out);
            match read {
                Ok(now) => {
                    failed = 0;
                    let x = now.head();
                    match (now.state(), now.merge_commit()) {
                        (PrState::Merged, Some(m)) if x == self.head => {
                            tracked.apply(Fact::Merged);
                            return Ok(Waited::Merged(m));
                        }
                        (PrState::Merged, Some(m)) => {
                            return Err(Refusal::new(
                                "shipmaster",
                                &format!("PR #{n} was merged at {}, not at {h}", x.as_str()),
                                &format!(
                                    "shipmaster read shipcraft/ci and shipcraft/review at {h} only"
                                ),
                                &format!(
                                    "check the statuses of {} on {url} and main after the merge commit {}",
                                    x.as_str(),
                                    m.as_str()
                                ),
                            ));
                        }
                        (PrState::Closed, _) => {
                            return Err(Refusal::new(
                                "shipmaster",
                                &format!("PR #{n} was closed without a merge"),
                                &format!("gh pr view {n} says CLOSED and gives no merge commit"),
                                &format!(
                                    "reopen it at {url} and merge it yourself with shipcraft merge {n}, or start the item over as AGENTS.md says; shipmaster run does not resume"
                                ),
                            ));
                        }
                        (PrState::Open, _) if x != self.head => {
                            tracked.report(Report::Head(x));
                            let x = x.as_str();
                            return Err(Refusal::new(
                                "shipmaster",
                                &format!("PR #{n} has a new head {x} while shipmaster waited"),
                                &format!(
                                    "shipcraft/ci and shipcraft/review were read at {h}, and nothing has judged {x} yet"
                                ),
                                &format!(
                                    "run shipcraft pr on {} to judge {x}, then merge it yourself with shipcraft merge {n}",
                                    self.branch
                                ),
                            ));
                        }
                        // Item 020: open at the recorded head, past the limit. Item 147: a
                        // message comes before the limit.
                        (PrState::Open, _) => {
                            if let Some(message) = self.message(rows, &mut said, progress) {
                                return Ok(Waited::Message(message));
                            }
                            if let (Some((minutes, started)), Some((_, wall))) =
                                (limit, rows.merge_wait())
                            {
                                let elapsed = wall
                                    .now()
                                    .unix_millis()
                                    .saturating_sub(started.unix_millis());
                                if elapsed >= u64::from(minutes) * 60_000 {
                                    notify(
                                        rows,
                                        NoticeKind::MergeTimeout,
                                        self.id,
                                        n,
                                        url,
                                        self.head,
                                        progress,
                                    );
                                    return Err(Refusal::new(
                                        "shipmaster",
                                        &format!("PR #{n} was not merged within {minutes} min"),
                                        &format!(
                                            "shipmaster read PR #{n} open at {h} for {minutes} min or more, with no merge, no close and no new head (the limit --merge-wait gave); shipmaster never merges"
                                        ),
                                        &format!(
                                            "PR #{n} stays open at {url}; merge it yourself with shipcraft merge {n} once you checked it, then run shipmaster run again: it reads the merge and ends the item; to wait longer before the merge, run the same command with a larger --merge-wait or without it, keeping its --ci-cap and --review-cap"
                                        ),
                                    ));
                                }
                            }
                        }
                        // Merged with no merge commit yet.
                        _ => {}
                    }
                }
                // Item 078: a read past its deadline counts as a failed one; item 096: so does a
                // cancelled read.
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
                                    "{what} failed {FAILED_READS} times in a row while shipmaster waited"
                                ),
                                &detail,
                                &next,
                            ),
                        ));
                    }
                    progress(&RunEvent::Line(format!(
                        "shipmaster: {what} failed: {detail}; reading again in {} s",
                        self.poll.as_secs()
                    )));
                }
                Err(error) => return Err(port_refusal(error, &next)),
            }
            self.clock.sleep(self.poll);
        }
    }
}

/// The refusal `orq run` writes when SIGINT, SIGTERM or SIGHUP interrupts it after
/// `shipcraft pr` started (item 009 choice 13). `pr` is the PR's number and url once read.
/// Pure: reads nothing.
pub fn interrupted_pr_refusal(signal: &str, branch: &str, pr: Option<(u64, &str)>) -> Refusal {
    match pr {
        Some((n, url)) => Refusal::new(
            "shipmaster",
            "shipmaster run was interrupted",
            &format!("shipmaster got {signal} after shipcraft pr opened PR #{n}"),
            &format!(
                "PR #{n} stays open at {url}; merge it yourself with shipcraft merge {n} once shipcraft/ci and shipcraft/review pass at its head, or start a review round as AGENTS.md says; shipmaster never merges"
            ),
        ),
        None => Refusal::new(
            "shipmaster",
            "shipmaster run was interrupted",
            &format!("shipmaster got {signal} while shipcraft pr ran on {branch}"),
            &format!(
                "check whether shipcraft pr still runs and gh pr view {branch}, then run shipcraft pr on {branch} again and merge the PR yourself"
            ),
        ),
    }
}

// Item 137: the rerun of a run whose failed jobs got no runner.
mod rerun;
use rerun::Judged;

// Item 010: the mechanical lane, and `run_item` on either lane.
mod item;
pub use item::*;

// Item 012: `run_item` with the run lock and the attempt journal.
mod journaled;
pub use journaled::*;

/// The refusal of a signal after the change `change` was committed and before shipmaster
/// read it on PR `pr` (its number and url). Pure (item 151).
pub fn interrupted_change_refusal(
    signal: &str,
    branch: &str,
    pr: (u64, &str),
    change: &Sha,
) -> Refusal {
    let (n, url) = pr;
    let c = change.as_str();
    Refusal::new(
        "shipmaster",
        "shipmaster run was interrupted",
        &format!(
            "shipmaster got {signal} after the change {c} was committed and before shipmaster read it on PR #{n}, so that PR may not hold the change"
        ),
        &format!(
            "do not merge PR #{n} yet: its checks can pass without the change ({url}); run shipmaster run again: it reads PR #{n} again, and pushes the change {c} only when that PR can still take it; do not run shipcraft pr on {branch} before that: it can open a second PR"
        ),
    )
}
