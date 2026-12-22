include!("../../shipmaster-cli/tests/fixtures/me.rs");

use shipmaster_core::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;
const PATH: &str = "docs/items/item-002-rounds-and-sha.md";
const BRANCH: &str = "item/002-rounds-and-sha";
const LOCK: &str = ".shipcraft/locks/66a3beb6a1da.json";
const TEST: &str = "crates/x/tests/a.rs";
const GREEN_BRIEF: &str = include_str!("fixtures/brief-green.md");
const R: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const H: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const BRIEF: &str = include_str!("fixtures/brief-red.md");
fn paths(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).into()).collect()
}
fn codex() -> Role {
    Role {
        agent: "codex".into(),
        model: Some("gpt-6.1-sol".into()),
        effort: Some("medium".into()),
    }
}
fn claude() -> Role {
    Role {
        agent: "claude".into(),
        model: None,
        effort: None,
    }
}
fn pop<T>(q: &RefCell<VecDeque<T>>) -> T {
    q.borrow_mut()
        .pop_front()
        .expect("unexpected extra port call")
}
fn queue<T>(v: Vec<T>) -> RefCell<VecDeque<T>> {
    RefCell::new(v.into())
}
struct Fake {
    calls: RefCell<Vec<String>>,
    roles: Result<Option<Roles>, ToolError>,
    spec: ItemSpec,
    status: RefCell<VecDeque<Result<ProjectStatus, ToolError>>>,
    root: Result<PathBuf, ToolError>,
    branches: RefCell<VecDeque<String>>,
    dirty: RefCell<VecDeque<Vec<String>>>,
    committed: RefCell<VecDeque<Vec<String>>>,
    exists: bool,
    item_committed: bool,
    old_lock: bool,
    brief: Option<String>,
    create: Result<(), ToolError>,
    sessions: RefCell<VecDeque<Result<SessionEnd, ToolError>>>,
    green_brief: Option<String>,
    heads: RefCell<VecDeque<Result<String, ToolError>>>,
    ancestor: bool,
    head_paths: Vec<String>,
    lock_committed: bool,
    red: Result<String, ToolError>,
    commits: RefCell<VecDeque<Result<(), ToolError>>>,
    requests: RefCell<Vec<SessionRequest>>,
    pr_end: Result<(), ToolError>,
    lookup: Result<Option<PullRequest>, ToolError>,
    statuses: Result<Vec<CommitStatus>, ToolError>,
    views: RefCell<VecDeque<Result<PullRequest, ToolError>>>,
    pr_args: RefCell<Vec<(String, String)>>,
}
impl Fake {
    fn new() -> Self {
        Self {
            calls: RefCell::new(vec![]),
            roles: Ok(Some(Roles {
                red: Some(codex()),
                green: Some(claude()),
                review: Some(codex()),
            })),
            spec: ItemSpec::new("002", "A title", Lane::Behavior, Some("fn run();"))
                .with_path(PATH),
            status: queue(vec![
                Ok(ProjectStatus::new("main", &[])),
                Ok(ProjectStatus::new(BRANCH, &[LOCK])),
                Ok(ProjectStatus::new(BRANCH, &[])),
            ]),
            root: Ok(PathBuf::from("/work/project")),
            branches: queue(vec!["main".into(), BRANCH.into(), BRANCH.into()]),
            dirty: queue(vec![vec![], paths(&[TEST]), vec![], vec![]]),
            committed: queue(vec![vec![], paths(&[LOCK, TEST])]),
            exists: false,
            item_committed: true,
            old_lock: false,
            brief: Some(BRIEF.into()),
            create: Ok(()),
            sessions: queue(vec![
                Ok(SessionEnd::new(Some(0), false)),
                Ok(SessionEnd::new(Some(0), false)),
            ]),
            green_brief: Some(GREEN_BRIEF.into()),
            heads: queue(vec![Ok(R.into()), Ok(H.into()), Ok(H.into())]),
            ancestor: true,
            head_paths: paths(&[LOCK]),
            lock_committed: true,
            red: Ok(LOCK.into()),
            commits: queue(vec![Ok(()), Ok(())]),
            requests: RefCell::new(vec![]),
            pr_end: Ok(()),
            lookup: Ok(Some(pr(PrState::Open, H, None))),
            statuses: Ok(good()),
            views: queue(vec![
                Ok(pr(PrState::Open, H, None)),
                Ok(pr(PrState::Merged, H, Some(M))),
            ]),
            pr_args: RefCell::new(vec![]),
        }
    }
    fn call(&self, s: &str) {
        self.calls.borrow_mut().push(s.into());
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
    fn run(&self) -> (Result<GreenRun, Refusal>, Vec<String>) {
        let ports = RunPorts::new(self, self, self, self, self, self, self);
        let green = GreenPorts::new(&ports, self);
        let mut progress = vec![];
        let result = run_green(
            "project",
            "002",
            "main",
            Duration::from_secs(3),
            &green,
            &mut |s| {
                self.call(s);
                progress.push(s.into());
            },
        );
        (result, progress)
    }
    fn pr_run(&self) -> (Result<PrRun, Refusal>, Vec<String>) {
        let ports = RunPorts::new(self, self, self, self, self, self, self);
        let green = GreenPorts::new(&ports, self);
        let pr = PrPorts::new(&green, self, self, self);
        let mut progress = vec![];
        let result = run_pr(
            "project",
            "002",
            "main",
            Duration::from_secs(3),
            Duration::from_secs(30),
            &pr,
            &mut |s| {
                self.call(s);
                progress.push(s.into());
            },
        );
        (result, progress)
    }
    fn nothing(&mut self) {
        self.heads = queue(vec![Ok(R.into()), Ok(R.into())]);
    }
    fn green_end(&mut self, end: Result<SessionEnd, ToolError>) {
        self.sessions = queue(vec![Ok(SessionEnd::new(Some(0), false)), end]);
    }
    fn count(&self, name: &str) -> usize {
        self.calls().iter().filter(|s| s.as_str() == name).count()
    }
}
impl ShipcraftRead for Fake {
    fn roles(&self) -> Result<Option<Roles>, ToolError> {
        self.call("roles");
        self.roles.clone()
    }
    fn status(&self) -> Result<ProjectStatus, ToolError> {
        self.call("status");
        pop(&self.status)
    }
}
impl ItemSource for Fake {
    fn load(&self, item: &str) -> Result<ItemSpec, ItemError> {
        assert_eq!(item, "002");
        self.call("load");
        Ok(self.spec.clone())
    }
}
impl ShipcraftBriefs for Fake {
    fn brief(&self, phase: Phase) -> Result<Option<String>, ToolError> {
        self.call(&format!("brief:{phase:?}"));
        Ok(if phase == Phase::Red {
            self.brief.clone()
        } else {
            self.green_brief.clone()
        })
    }
}
impl ShipcraftRed for Fake {
    fn red(&self) -> Result<String, ToolError> {
        self.call("red");
        self.red.clone()
    }
}
impl VcsRead for Fake {
    fn root(&self) -> Result<PathBuf, ToolError> {
        self.call("root");
        self.root.clone()
    }
    fn current_branch(&self) -> Result<String, ToolError> {
        self.call("current_branch");
        Ok(pop(&self.branches))
    }
    fn branch_exists(&self, name: &str) -> Result<bool, ToolError> {
        assert_eq!(name, BRANCH);
        self.call("branch_exists");
        Ok(self.exists)
    }
    fn changed_paths(&self) -> Result<Vec<String>, ToolError> {
        self.call("changed_paths");
        Ok(pop(&self.dirty))
    }
    fn changed_since(&self, base: &str) -> Result<Vec<String>, ToolError> {
        assert_eq!(base, "main");
        self.call("changed_since");
        Ok(pop(&self.committed))
    }
    fn is_committed(&self, path: &str) -> Result<bool, ToolError> {
        self.call(&format!("is_committed:{path}"));
        Ok(if path == PATH {
            self.item_committed
        } else {
            if path == LOCK {
                self.lock_committed
            } else {
                self.old_lock
            }
        })
    }
}
impl VcsWrite for Fake {
    fn create_branch(&self, name: &str) -> Result<(), ToolError> {
        assert_eq!(name, BRANCH);
        self.call("create_branch");
        self.create.clone()
    }
    fn stage_all(&self) -> Result<(), ToolError> {
        self.call("stage_all");
        Ok(())
    }
    fn commit(&self, message: &str) -> Result<(), ToolError> {
        self.call(&format!("commit:{message}"));
        pop(&self.commits)
    }
}
impl AgentRunner for Fake {
    fn run(&self, req: &SessionRequest) -> Result<SessionEnd, ToolError> {
        self.call("run");
        self.requests.borrow_mut().push(req.clone());
        pop(&self.sessions)
    }
}

impl VcsHistory for Fake {
    fn head(&self) -> Result<String, ToolError> {
        self.call("head");
        pop(&self.heads)
    }
    fn contains(&self, commit: &str) -> Result<bool, ToolError> {
        assert_eq!(commit, R);
        self.call("contains");
        Ok(self.ancestor)
    }
    fn changed_by_head(&self) -> Result<Vec<String>, ToolError> {
        self.call("changed_by_head");
        Ok(self.head_paths.clone())
    }
}

const U: &str = "https://github.com/victorassisalves/shipcraft-orchestrator/pull/13";
const M: &str = "042d9f72856b2055767864d16ee947dea750d7c3";
const N: &str = "cccccccccccccccccccccccccccccccccccccccc";
const C: &str = "shipcraft refused: PR #8 is not ready: review requested changes\nWhy: merging requires green CI and review on the latest PR commit\nNext: fix what the layer reported, commit and run shipcraft pr again";
fn sha(s: &str) -> Sha {
    Sha::parse(s).unwrap()
}
fn pr(state: PrState, head: &str, merge: Option<&str>) -> PullRequest {
    PullRequest::new(13, state, sha(head), merge.map(sha), U)
}
fn good() -> Vec<CommitStatus> {
    vec![
        CommitStatus::new(
            "shipcraft/ci",
            StatusState::Success,
            "on this machine: CI passed",
        ),
        CommitStatus::new(
            "shipcraft/review",
            StatusState::Success,
            "on this machine: APPROVE, Blocking 0 (codex)",
        ),
    ]
}
fn refused() -> ToolError {
    ToolError::Refused(Refusal::verbatim(C).unwrap())
}
fn fail(what: &str, detail: &str) -> ToolError {
    ToolError::Failed {
        what: what.into(),
        detail: detail.into(),
    }
}
impl ShipcraftPr for Fake {
    fn pr(&self, title: &str, body: &str) -> Result<(), ToolError> {
        self.call("pr");
        self.pr_args.borrow_mut().push((title.into(), body.into()));
        self.pr_end.clone()
    }
}
impl Hosting for Fake {
    fn pull_request(&self, branch: &str) -> Result<Option<PullRequest>, ToolError> {
        assert_eq!(branch, BRANCH);
        self.call("pull_request");
        self.lookup.clone()
    }
    fn statuses(&self, commit: &Sha) -> Result<Vec<CommitStatus>, ToolError> {
        assert_eq!(*commit, sha(H));
        self.call("statuses");
        self.statuses.clone()
    }
    fn pull_request_number(&self, n: u64) -> Result<PullRequest, ToolError> {
        assert_eq!(n, 13);
        self.call("pull_request_number");
        pop(&self.views)
    }
}
impl Clock for Fake {
    fn sleep(&self, d: Duration) {
        assert_eq!(d, Duration::from_secs(30));
        self.call("sleep");
    }
}
fn next() -> String {
    format!(
        "check gh pr view {BRANCH} (shipcraft pr may have pushed the branch and opened its PR), fix what failed, then run shipcraft pr on {BRANCH} again and merge the PR yourself"
    )
}
fn wait() -> String {
    format!(
        "{me}: waiting for your merge of PR #13 (shipcraft merge 13, or the button on {U}); {me} never merges",
        me = me!()
    )
}
fn wait_next() -> String {
    format!(
        "PR #13 stays open at {U}; merge it yourself with shipcraft merge 13 once you checked it; {me} run does not resume",
        me = me!()
    )
}
fn err(f: &Fake, what: &str, why: &str, next: &str) -> Vec<String> {
    let (r, p) = f.pr_run();
    assert_eq!(
        r.unwrap_err(),
        Refusal::new(me!(), what, why, next),
        "{what}"
    );
    p
}
fn no_wait(f: &Fake) {
    assert_eq!(f.count("pull_request_number"), 0);
    assert_eq!(f.count("sleep"), 0);
}
fn quote_lines() -> Vec<String> {
    std::iter::once(concat!(me!(), ": shipcraft pr refused:").into())
        .chain(C.lines().map(|s| format!("{me}: > {s}", me = me!())))
        .collect()
}
fn prefix() -> Vec<String> {
    vec![
        concat!(me!(), ": item 002: A title").into(),
        format!("{me}: branch {BRANCH} created from main", me = me!()),
        format!("{me}: red started: {}", codex(), me = me!()),
        concat!(me!(), ": red ended: exit 0").into(),
        format!("{me}: shipcraft red: locked {LOCK}", me = me!()),
        concat!(me!(), ": commit: test: RED for item 002").into(),
        format!("{me}: red committed: lock {LOCK}", me = me!()),
        concat!(me!(), ": green started: claude").into(),
        concat!(me!(), ": green ended: exit 0").into(),
        format!("{me}: green committed: lock {LOCK} closed", me = me!()),
    ]
}
#[test] // AC 1
fn approved_path_uses_head_facts_exact_progress_and_frozen_pr_request() {
    for n in 0..3 {
        let mut f = Fake::new();
        if n == 1 {
            f.statuses.as_mut().unwrap()[1] = CommitStatus::new(
                "shipcraft/review",
                StatusState::Success,
                "on this machine: verdict from codex reused (same file versions)",
            );
        }
        if n == 2 {
            f.statuses.as_mut().unwrap()[0] =
                CommitStatus::new("shipcraft/ci", StatusState::Success, "a\nb\u{1b}");
        }
        let (r, p) = f.pr_run();
        let r = r.unwrap();
        assert_eq!(r.item(), &f.spec, "subcase {n}");
        assert_eq!(r.branch(), BRANCH);
        assert_eq!(r.lock(), LOCK);
        assert_eq!(r.number(), 13);
        assert_eq!(r.url(), U);
        assert_eq!(r.head(), sha(H));
        assert_eq!(r.merge_commit(), sha(M));
        let mut want = prefix();
        want.extend([
            concat!(me!(), ": shipcraft pr started: feat: item 002, A title").into(),
            concat!(me!(), ": shipcraft pr ended: exit 0").into(),
            format!("{me}: pr #13 {U} at {H}", me = me!()),
            format!(
                "{me}: ci passed at {H}: {}",
                if n == 2 {
                    "ab"
                } else {
                    "on this machine: CI passed"
                },
                me = me!()
            ),
            format!(
                "{me}: review approved at {H}: {}",
                if n == 1 {
                    "on this machine: verdict from codex reused (same file versions)"
                } else {
                    "on this machine: APPROVE, Blocking 0 (codex)"
                },
                me = me!()
            ),
            wait(),
            format!("{me}: merged {M}", me = me!()),
            concat!(me!(), ": done: item 002").into(),
        ]);
        assert_eq!(p, want, "subcase {n}");
        assert_eq!(
            *f.pr_args.borrow(),
            [(
                "feat: item 002, A title".into(),
                format!(
                    "Item 002: A title\n\nItem file: {PATH}\nOpened by {me} run on {BRANCH}. {me} never merges; the owner does (ADR-009).\n",
                    me = me!()
                )
            )]
        );
        for (name, count) in [
            ("status", 3),
            ("head", 3),
            ("pr", 1),
            ("pull_request", 1),
            ("statuses", 1),
            ("pull_request_number", 2),
            ("sleep", 1),
        ] {
            assert_eq!(f.count(name), count, "subcase {n}: {name}");
        }
        let calls = f.calls();
        let at = calls.iter().position(|s| s == "pr").unwrap();
        assert_eq!(calls[..at].iter().filter(|s| *s == "head").count(), 3);
        assert_eq!(calls[..at].iter().filter(|s| *s == "status").count(), 3);
        assert_eq!(
            calls[at..]
                .iter()
                .filter(|s| !s.starts_with(concat!(me!(), ":")))
                .cloned()
                .collect::<Vec<_>>(),
            paths(&[
                "pr",
                "pull_request",
                "statuses",
                "pull_request_number",
                "sleep",
                "pull_request_number"
            ])
        );
    }
}
#[test] // AC 2
fn ci_failure_and_error_stop_and_quote_shipcraft_only_when_needed() {
    for n in 0..3 {
        let mut f = Fake::new();
        if n == 1 {
            f.pr_end = Err(refused());
        }
        let error = n == 2;
        let state = if error {
            StatusState::Error
        } else {
            StatusState::Failure
        };
        let d = if error {
            "on this machine: CI refused (shipcraft pr output says why)"
        } else {
            "on this machine: shipcraft ci failed (exit code 1)"
        };
        f.statuses = Ok(vec![CommitStatus::new("shipcraft/ci", state, d)]);
        let what = if error {
            "shipcraft/ci ended in error on PR #13"
        } else {
            "shipcraft/ci did not pass on PR #13"
        };
        let remedy = if error {
            format!(
                "read .git/shipcraft/output/ci.log, fix what made CI refuse, then run shipcraft pr on {BRANCH} again and merge it yourself with shipcraft merge 13; {me} run does not run fix rounds yet",
                me = me!()
            )
        } else {
            format!(
                "read .git/shipcraft/output/ci.log (Shipcraft's CI log), fix the failure on {BRANCH} as AGENTS.md says (a behavior fix takes a new RED and GREEN), then run shipcraft pr on {BRANCH} and merge it yourself with shipcraft merge 13; {me} run does not run fix rounds yet",
                me = me!()
            )
        };
        let p = err(
            &f,
            what,
            &format!(
                "shipcraft/ci is {} at {H}: {d}",
                if error { "error" } else { "failure" }
            ),
            &remedy,
        );
        let mut tail = vec![format!("{me}: pr #13 {U} at {H}", me = me!())];
        if n == 1 {
            tail.extend(quote_lines());
            assert!(p.contains(&concat!(me!(), ": shipcraft pr ended: refused").into()));
        }
        assert!(p.ends_with(&tail), "subcase {n}");
        no_wait(&f);
    }
}
#[test] // AC 3
fn review_failure_opens_manual_round_but_error_retries_shipcraft() {
    for n in 0..2 {
        let mut f = Fake::new();
        if n == 0 {
            f.pr_end = Err(refused());
        }
        let d = if n == 0 {
            "on this machine: CHANGES REQUESTED, Blocking 1 (codex)"
        } else {
            "on this machine: review error (timeout)"
        };
        f.statuses.as_mut().unwrap()[1] = CommitStatus::new(
            "shipcraft/review",
            if n == 0 {
                StatusState::Failure
            } else {
                StatusState::Error
            },
            d,
        );
        let remedy = if n == 0 {
            format!(
                "read the review on {U} and start a review round on {BRANCH} as AGENTS.md says (only Blocking findings open one: a new RED, then a GREEN), then run shipcraft pr on {BRANCH} and merge it yourself with shipcraft merge 13; {me} run does not run review rounds yet",
                me = me!()
            )
        } else {
            format!(
                "run shipcraft pr on {BRANCH} again (Shipcraft runs the review again); if it errors again, change the reviewer or the timeout as Shipcraft says, then merge it yourself with shipcraft merge 13; {me} run does not run review rounds yet",
                me = me!()
            )
        };
        let p = err(
            &f,
            if n == 0 {
                "shipcraft/review did not approve PR #13"
            } else {
                "shipcraft/review ended in error on PR #13"
            },
            &format!(
                "shipcraft/review is {} at {H}: {d}",
                if n == 0 { "failure" } else { "error" }
            ),
            &remedy,
        );
        let mut tail = vec![format!(
            "{me}: ci passed at {H}: on this machine: CI passed",
            me = me!()
        )];
        if n == 0 {
            tail.extend(quote_lines());
        }
        assert!(p.ends_with(&tail), "subcase {n}");
        no_wait(&f);
    }
}
#[test] // AC 4
fn missing_pending_refused_and_duplicate_statuses_follow_table() {
    for n in 0..6 {
        let mut f = Fake::new();
        match n {
            0 => f.statuses = Ok(vec![]),
            1 | 3 => {
                f.statuses = Ok(vec![CommitStatus::new(
                    "shipcraft/ci",
                    StatusState::Pending,
                    "",
                )])
            }
            2 => {
                f.statuses.as_mut().unwrap()[1] =
                    CommitStatus::new("shipcraft/review", StatusState::Pending, "")
            }
            5 => f.statuses.as_mut().unwrap().insert(
                1,
                CommitStatus::new("shipcraft/ci", StatusState::Failure, "stale"),
            ),
            _ => {}
        }
        if n == 3 || n == 4 {
            f.pr_end = Err(refused());
        }
        if n < 3 {
            let layer = if n == 2 { "review" } else { "ci" };
            err(
                &f,
                &format!("no shipcraft/{layer} result on PR #13 at {H}"),
                &format!(
                    "shipcraft pr exited 0, but shipcraft/{layer} is {} at {H} ({me} 0.1 needs that layer to run on this machine)",
                    if n == 0 { "missing" } else { "pending" },
                    me = me!()
                ),
                &next(),
            );
        } else {
            let (r, p) = f.pr_run();
            if n == 5 {
                assert!(r.is_ok(), "{r:?}");
            } else {
                assert_eq!(r.unwrap_err().text(), C);
                assert!(!p.iter().any(|s| s.contains(concat!(me!(), ": >"))));
            }
        }
        if n != 5 {
            no_wait(&f);
        }
    }
}
#[test] // AC 5
fn pr_tool_errors_and_absent_pr_stop_at_first_failed_port() {
    for n in 0..4 {
        let mut f = Fake::new();
        match n {
            0 => {
                f.pr_end = Err(ToolError::Missing {
                    program: "shipcraft".into(),
                })
            }
            1 => f.pr_end = Err(fail("shipcraft pr", "exit 97")),
            2 => {
                f.pr_end = Err(refused());
                f.lookup = Ok(None)
            }
            _ => f.lookup = Ok(None),
        }
        if n == 2 {
            assert_eq!(f.pr_run().0.unwrap_err().text(), C);
        } else {
            let (what, why): (String, String) = match n {
                0 => (
                    "shipcraft is not installed or not on PATH".into(),
                    concat!(me!(), " run starts shipcraft and could not find it").into(),
                ),
                1 => ("shipcraft pr failed".into(), "exit 97".into()),
                _ => (
                    format!("no PR for {BRANCH} after shipcraft pr"),
                    format!("shipcraft pr exited 0, and gh pr view {BRANCH} found no PR"),
                ),
            };
            let p = err(&f, &what, &why, &next());
            if n < 2 {
                assert_eq!(
                    p.last().unwrap(),
                    concat!(me!(), ": shipcraft pr started: feat: item 002, A title")
                );
            }
        }
        assert_eq!(f.count("pull_request"), usize::from(n >= 2), "subcase {n}");
        assert_eq!(f.count("statuses"), 0);
        no_wait(&f);
    }
}
#[test] // AC 6
fn invalid_initial_pr_and_head_refuse_before_statuses_with_quotes() {
    for n in 0..7 {
        let mut f = Fake::new();
        let (what, why): (String, String) = match n {
            0 | 6 => {
                f.lookup = Ok(Some(pr(PrState::Open, N, None)));
                (
                    format!("PR #13 head {N} is not HEAD {H} of {BRANCH}"),
                    concat!(
                        me!(),
                        " reads CI and review only for the commit whose lock closed"
                    )
                    .into(),
                )
            }
            1 | 2 => {
                f.lookup = Ok(Some(pr(
                    if n == 1 {
                        PrState::Closed
                    } else {
                        PrState::Merged
                    },
                    H,
                    None,
                )));
                (
                    format!(
                        "PR #13 for {BRANCH} is {}, not open",
                        if n == 1 { "closed" } else { "merged" }
                    ),
                    concat!(
                        me!(),
                        " waits for the merge only on an open PR whose CI and review it read"
                    )
                    .into(),
                )
            }
            3 | 5 => {
                f.lookup = Err(fail("gh pr view", "exit 1: boom"));
                ("gh pr view failed".into(), "exit 1: boom".into())
            }
            _ => {
                f.heads = queue(vec![Ok(R.into()), Ok(H.into()), Ok("zz".into())]);
                (
                    format!("HEAD of {BRANCH} is not a commit id: zz"),
                    concat!(me!(), " reads CI and review only for a full commit id").into(),
                )
            }
        };
        if n >= 5 {
            f.pr_end = Err(refused());
        }
        let remedy = if n == 4 {
            format!(
                "set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH} to start over (this drops any commit on {BRANCH}), or finish the item by hand on {BRANCH}"
            )
        } else if matches!(n, 0 | 1 | 2 | 6) {
            // Item 157 (E41): a merged, closed or moved PR never sends the person to shipcraft pr on the branch.
            state_next(n)
        } else {
            next()
        };
        let p = err(&f, &what, &why, &remedy);
        assert_eq!(f.count("statuses"), 0);
        no_wait(&f);
        assert!(!p.iter().any(|s| s.starts_with(concat!(me!(), ": pr #"))));
        if n >= 5 {
            assert!(p.ends_with(&quote_lines()), "subcase {n}");
        }
        if n == 4 {
            assert_eq!(f.count("pr"), 0);
        }
    }
}
#[test] // AC 7
fn wait_rejects_closed_and_changed_heads_and_waits_for_merge_commit() {
    for n in 0..4 {
        let mut f = Fake::new();
        f.views = queue(match n {
            0 => vec![Ok(pr(PrState::Closed, H, None))],
            1 => vec![Ok(pr(PrState::Open, N, None))],
            2 => vec![Ok(pr(PrState::Merged, N, Some(M)))],
            _ => vec![
                Ok(pr(PrState::Open, H, None)),
                Ok(pr(PrState::Merged, H, None)),
                Ok(pr(PrState::Merged, H, Some(M))),
            ],
        });
        let (what, why, next) = match n {
            0 => (
                "PR #13 was closed without a merge".into(),
                "gh pr view 13 says CLOSED and gives no merge commit".into(),
                format!(
                    "reopen it at {U} and merge it yourself with shipcraft merge 13, or start the item over as AGENTS.md says; {me} run does not resume",
                    me = me!()
                ),
            ),
            1 => (
                format!("PR #13 has a new head {N} while {me} waited", me = me!()),
                format!(
                    "shipcraft/ci and shipcraft/review were read at {H}, and nothing has judged {N} yet"
                ),
                format!(
                    "run shipcraft pr on {BRANCH} to judge {N}, then merge it yourself with shipcraft merge 13"
                ),
            ),
            _ => (
                format!("PR #13 was merged at {N}, not at {H}"),
                format!(
                    "{me} read shipcraft/ci and shipcraft/review at {H} only",
                    me = me!()
                ),
                format!("check the statuses of {N} on {U} and main after the merge commit {M}"),
            ),
        };
        if n < 3 {
            let p = err(&f, &what, &why, &next);
            assert_eq!(p.last(), Some(&wait()));
            assert_eq!(f.count("sleep"), 0);
        } else {
            let (r, p) = f.pr_run();
            assert!(r.is_ok(), "{r:?}");
            assert!(p.ends_with(&[
                format!("{me}: merged {M}", me = me!()),
                concat!(me!(), ": done: item 002").into()
            ]));
            assert_eq!(f.count("sleep"), 2);
        }
    }
}
#[test] // AC 8
fn failed_wait_reads_retry_four_times_reset_on_success_and_refuse_missing() {
    for n in 0..4 {
        let mut f = Fake::new();
        let mut v = vec![Err(fail("gh pr view", "exit 1: offline")); if n == 1 { 5 } else { 4 }];
        if n == 2 {
            v.insert(0, Ok(pr(PrState::Open, H, None)));
            v.insert(0, Err(fail("gh pr view", "exit 1: offline")));
        }
        if n == 3 {
            v = vec![Err(ToolError::Missing {
                program: "gh".into(),
            })];
        } else if n != 1 {
            v.push(Ok(pr(PrState::Merged, H, Some(M))));
        }
        f.views = queue(v);
        let p = if n == 1 {
            err(
                &f,
                concat!(
                    "gh pr view failed 5 times in a row while ",
                    me!(),
                    " waited"
                ),
                "exit 1: offline",
                &wait_next(),
            )
        } else if n == 3 {
            err(
                &f,
                "gh is not installed or not on PATH",
                concat!(me!(), " run starts gh and could not find it"),
                &wait_next(),
            )
        } else {
            let (r, p) = f.pr_run();
            assert!(r.is_ok(), "{r:?}");
            p
        };
        let retries = if n == 3 {
            0
        } else if n == 2 {
            5
        } else {
            4
        };
        assert_eq!(
            p.iter()
                .filter(|s| *s
                    == concat!(
                        me!(),
                        ": gh pr view failed: exit 1: offline; reading again in 30 s"
                    ))
                .count(),
            retries,
            "subcase {n}"
        );
        assert_eq!(
            f.count("sleep"),
            retries + usize::from(n == 2),
            "subcase {n}"
        );
    }
}
fn inherited(n: usize) -> Fake {
    let mut f = Fake::new();
    match n {
        0 => f.spec = ItemSpec::new("002", "A title", Lane::Mechanical, None).with_path(PATH),
        1 => f.green_brief = None,
        2 => {
            f.nothing();
            f.green_end(Ok(SessionEnd::new(None, true)));
        }
        3 => {
            f.status = queue(vec![
                Ok(ProjectStatus::new("main", &[])),
                Ok(ProjectStatus::new(BRANCH, &[LOCK])),
                Ok(ProjectStatus::new(BRANCH, &[LOCK])),
            ])
        }
        _ => f.head_paths = paths(&["src/lib.rs"]),
    }
    f
}
#[test] // AC 9
fn inherited_refusals_match_run_green_without_any_pr_ports() {
    for n in 0..5 {
        let expected = inherited(n).run();
        let f = inherited(n);
        let (r, p) = f.pr_run();
        assert_eq!(r.unwrap_err(), expected.0.unwrap_err(), "subcase {n}");
        assert_eq!(p, expected.1, "subcase {n}");
        for name in [
            "pr",
            "pull_request",
            "statuses",
            "pull_request_number",
            "sleep",
        ] {
            assert_eq!(f.count(name), 0, "subcase {n}: {name}");
        }
    }
}
#[test] // AC 10
fn interrupted_pr_refusals_name_open_pr_or_running_shipcraft() {
    assert_eq!(
        interrupted_pr_refusal("SIGINT", BRANCH, Some((13, U))).to_string(),
        format!(
            "{me} refused: {me} run was interrupted\nWhy: {me} got SIGINT after shipcraft pr opened PR #13\nNext: PR #13 stays open at {U}; merge it yourself with shipcraft merge 13 once shipcraft/ci and shipcraft/review pass at its head, or start a review round as AGENTS.md says; {me} never merges",
            me = me!()
        )
    );
    assert_eq!(
        interrupted_pr_refusal("SIGTERM", BRANCH, None).to_string(),
        format!(
            "{me} refused: {me} run was interrupted\nWhy: {me} got SIGTERM while shipcraft pr ran on {BRANCH}\nNext: check whether shipcraft pr still runs and gh pr view {BRANCH}, then run shipcraft pr on {BRANCH} again and merge the PR yourself",
            me = me!()
        )
    );
}
#[test] // AC 11
fn sha_as_str_is_lowercase_full_length_and_round_trips() {
    for input in ["ABCDEF0123".repeat(4), "ABCDEF01".repeat(8), H.into()] {
        let s = sha(&input);
        assert_eq!(s.as_str(), input.to_ascii_lowercase(), "{input}");
        assert_eq!(Sha::parse(s.as_str()), Some(s), "{input}");
    }
}

#[test]
fn a_timed_out_merge_read_is_counted_as_a_failed_read() {
    let mut f = Fake::new();
    f.views = queue(vec![
        Err(ToolError::TimedOut {
            what: "gh pr view".into(),
            detail: "timed out after 300 s".into(),
        }),
        Ok(pr(PrState::Merged, H, Some(M))),
    ]);
    let (r, p) = f.pr_run();
    assert!(r.is_ok(), "{r:?}");
    assert!(
        p.contains(
            &concat!(
                me!(),
                ": gh pr view failed: timed out after 300 s; reading again in 30 s"
            )
            .into()
        )
    );
    assert!(p.ends_with(&[
        format!("{me}: merged {M}", me = me!()),
        concat!(me!(), ": done: item 002").into()
    ]));
    assert_eq!(f.count("sleep"), 1);
}

#[test]
fn a_pr_merged_at_head_after_shipcraft_pr_sends_the_person_to_run_again() {
    let mut f = Fake::new();
    f.lookup = Ok(Some(pr(PrState::Merged, H, Some(M))));
    let p = err(
        &f,
        &format!("PR #13 for {BRANCH} is merged, not open"),
        concat!(
            me!(),
            " waits for the merge only on an open PR whose CI and review it read"
        ),
        &state_next(2),
    );
    assert!(!p.iter().any(|s| s.starts_with(concat!(me!(), ": pr #"))));
    assert_eq!(f.count("pr"), 1);
    assert_eq!(f.count("statuses"), 0);
    no_wait(&f);
}

fn state_next(n: usize) -> String {
    match n {
        0 | 6 => format!(
            "look at PR #13 first: its head {N} is not HEAD {H} of {BRANCH}; if {N} holds work that {H} does not, put the two together by hand; once PR #13 is merged, remove the item's worktree and end the item with shipmaster close <queue file> <project> 002 --pr=13; never run shipcraft pr on {BRANCH} now: it can overwrite {N} or open a second PR"
        ),
        1 => format!(
            "decide whether the item goes on: to go on, reopen PR #13 (gh pr reopen 13) and run shipmaster run again; else start the item over as AGENTS.md says; never run shipcraft pr on {BRANCH} now: it would open a second PR"
        ),
        2 => format!(
            "run shipmaster run again: it finds PR #13 merged at {H} and ends the item; never run shipcraft pr on {BRANCH} now: it would open a second PR"
        ),
        _ => panic!("no state-specific Next line for subcase {n}"),
    }
}
