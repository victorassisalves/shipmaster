#![allow(dead_code)] // Helpers copied unchanged from run_item.rs.
include!("../../shipmaster-cli/tests/fixtures/me.rs");

use shipmaster_core::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;
const PATH: &str = "docs/items/item-901-readme-word.md";
const BRANCH: &str = "item/901-readme-word";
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
    lookup: RefCell<VecDeque<Result<Option<PullRequest>, ToolError>>>,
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
            spec: ItemSpec::new("901", "Fix a word", Lane::Mechanical, None).with_path(PATH),
            status: queue(vec![
                Ok(ProjectStatus::new("main", &[])),
                Ok(ProjectStatus::new(BRANCH, &[])),
            ]),
            root: Ok(PathBuf::from("/work/project")),
            branches: queue(vec!["main".into(), BRANCH.into()]),
            dirty: queue(vec![vec![], vec![]]),
            committed: queue(vec![paths(&["README.md"])]),
            exists: false,
            item_committed: true,
            old_lock: false,
            brief: None,
            create: Ok(()),
            sessions: queue(vec![Ok(SessionEnd::new(Some(0), false))]),
            green_brief: None,
            heads: queue(vec![Ok(R.into()), Ok(H.into()), Ok(H.into())]),
            ancestor: true,
            head_paths: paths(&[LOCK]),
            lock_committed: true,
            red: Ok(LOCK.into()),
            commits: queue(vec![Ok(()), Ok(())]),
            requests: RefCell::new(vec![]),
            pr_end: Ok(()),
            lookup: queue(vec![Ok(Some(pr(PrState::Open, H, None)))]),
            statuses: Ok(good()),
            views: queue(vec![
                Ok(pr(PrState::Open, H, None)),
                Ok(pr(PrState::Merged, H, Some(M))),
            ]),
            pr_args: RefCell::new(vec![]),
        }
    }
    fn branch(&self) -> String {
        if self.spec.id() == "002" {
            "item/002-rounds-and-sha".into()
        } else {
            BRANCH.into()
        }
    }
    fn item_run(&self) -> (Result<ItemRun, Refusal>, Vec<String>) {
        let run = RunPorts::new(self, self, self, self, self, self, self);
        let green = GreenPorts::new(&run, self);
        let ports = PrPorts::new(&green, self, self, self);
        let mut progress = vec![];
        let result = run_item(
            "/work/project",
            self.spec.id(),
            "main",
            Duration::from_secs(3),
            Duration::from_secs(30),
            &ports,
            &mut |s| {
                self.call(s);
                progress.push(s.into());
            },
        );
        (result, progress)
    }
    fn red_run(&self) -> (Result<RedRun, Refusal>, Vec<String>) {
        let ports = RunPorts::new(self, self, self, self, self, self, self);
        let mut progress = vec![];
        let result = run_red(
            "/work/project",
            self.spec.id(),
            "main",
            Duration::from_secs(3),
            &ports,
            &mut |s| {
                self.call(s);
                progress.push(s.into());
            },
        );
        (result, progress)
    }
    fn files(&mut self) {
        self.heads = queue(vec![Ok(R.into()), Ok(R.into()), Ok(H.into())]);
        self.dirty = queue(vec![vec![], paths(&["README.md"]), vec![]]);
        self.committed = queue(vec![vec![]]);
    }
    fn call(&self, s: &str) {
        self.calls.borrow_mut().push(s.into());
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
    fn pr_run(&self) -> (Result<PrRun, Refusal>, Vec<String>) {
        let ports = RunPorts::new(self, self, self, self, self, self, self);
        let green = GreenPorts::new(&ports, self);
        let pr = PrPorts::new(&green, self, self, self);
        let mut progress = vec![];
        let result = run_pr(
            "/work/project",
            self.spec.id(),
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
        self.sessions = queue(vec![end]);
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
        assert_eq!(item, self.spec.id());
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
        assert_eq!(name, self.branch());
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
        Ok(if Some(path) == self.spec.path() {
            self.item_committed
        } else if path == LOCK {
            self.lock_committed
        } else {
            self.old_lock
        })
    }
}
impl VcsWrite for Fake {
    fn create_branch(&self, name: &str) -> Result<(), ToolError> {
        assert_eq!(name, self.branch());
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
        assert_eq!(branch, self.branch());
        self.call("pull_request");
        pop(&self.lookup)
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
fn recovery() -> String {
    format!(
        "set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH} to start over (this drops any commit on {BRANCH}), or finish the item by hand on {BRANCH}"
    )
}
fn lane_next() -> String {
    format!(
        "set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH}, move the item to the behavior lane (drop its Lane: mechanical line, add a ## Frozen interface section, commit it on main) and run {me} run again",
        me = me!()
    )
}
fn prefix() -> Vec<String> {
    paths(&[
        concat!(me!(), ": item 901: Fix a word"),
        &format!("{me}: branch {BRANCH} created from main", me = me!()),
        concat!(
            me!(),
            ": mechanical lane: no RED and no lock; the green session makes the change"
        ),
        concat!(me!(), ": green started: claude"),
        concat!(me!(), ": green ended: exit 0"),
        concat!(me!(), ": green committed: mechanical change, no lock"),
    ])
}
fn expected() -> Vec<String> {
    let mut p = prefix();
    p.extend(paths(&[
        concat!(me!(), ": shipcraft pr started: chore: item 901, Fix a word"),
        concat!(me!(), ": shipcraft pr ended: exit 0"),
        &format!("{me}: pr #13 {U} at {H}", me = me!()),
        &format!("{me}: ci passed at {H}: on this machine: CI passed", me = me!()),
        &format!("{me}: review approved at {H}: on this machine: APPROVE, Blocking 0 (codex)", me = me!()),
        &format!("{me}: waiting for your merge of PR #13 (shipcraft merge 13, or the button on {U}); {me} never merges", me = me!()),
        &format!("{me}: merged {M}", me = me!()),
        concat!(me!(), ": done: item 901"),
    ]));
    p
}
fn err(f: &Fake, what: &str, why: &str, next: &str, label: &str) -> Vec<String> {
    let (r, p) = f.item_run();
    assert_eq!(
        r.unwrap_err(),
        Refusal::new(me!(), what, why, next),
        "{label}"
    );
    p
}
fn count(f: &Fake, names: &[(&str, usize)], label: &str) {
    for &(name, n) in names {
        assert_eq!(f.count(name), n, "{label}: {name}");
    }
}
fn no_write(f: &Fake, label: &str) {
    count(
        f,
        &[
            ("stage_all", 0),
            ("commit:chore: mechanical change for item 901", 0),
            ("pr", 0),
        ],
        label,
    );
}
fn at(calls: &[String], name: &str, occurrence: usize) -> usize {
    calls
        .iter()
        .enumerate()
        .filter(|(_, s)| s.as_str() == name)
        .nth(occurrence)
        .unwrap()
        .0
}
fn behavior(n: usize) -> Fake {
    let mut f = Fake::new();
    let branch = "item/002-rounds-and-sha";
    f.spec = ItemSpec::new("002", "A title", Lane::Behavior, Some("fn run();"))
        .with_path("docs/items/item-002-rounds-and-sha.md");
    f.brief = Some(BRIEF.into());
    f.green_brief = Some(GREEN_BRIEF.into());
    f.branches = queue(vec!["main".into(), branch.into(), branch.into()]);
    f.status = queue(vec![
        Ok(ProjectStatus::new("main", &[])),
        Ok(ProjectStatus::new(branch, &[LOCK])),
        Ok(ProjectStatus::new(branch, &[])),
    ]);
    f.dirty = queue(vec![vec![], paths(&[TEST]), vec![], vec![]]);
    f.committed = queue(vec![vec![], paths(&[LOCK, TEST])]);
    f.sessions = queue(vec![
        Ok(SessionEnd::new(Some(0), false)),
        Ok(SessionEnd::new(Some(0), false)),
    ]);
    if n == 1 {
        f.nothing();
    }
    if n == 2 {
        f.pr_end = Err(refused());
        f.statuses.as_mut().unwrap()[1] = CommitStatus::new(
            "shipcraft/review",
            StatusState::Failure,
            "on this machine: CHANGES REQUESTED, Blocking 1 (codex)",
        );
    }
    f
}
// New ports share the eleven-port fake's ordered call log. Record rows separately so
// expected values never depend on the adapter's JSON formatting.
const GIT_DIR: &str = "/work/project/.git/worktrees/wt";
const COMMON: &str = "/work/project/.git";
const JOURNAL: &str = "/work/project/.git/orq/journal.jsonl";
const RUN_LOCK: &str = "/work/project/.git/worktrees/wt/orq/run.lock";
fn t(n: u64) -> Timestamp {
    Timestamp::from_unix_millis(1796565787119 + n)
}
fn session() -> SessionEnd {
    SessionEnd::new(Some(0), false)
        .with_session_id("s-1")
        .with_tokens(Tokens::new(1, 2, 3, 4, 5))
        .with_cost_usd(0.25)
}
fn mechanical() -> Fake {
    let mut f = Fake::new();
    f.green_end(Ok(session()));
    f
}
struct JournalFake<'a> {
    f: &'a Fake,
    dirs: Result<PathBuf, ToolError>,
    holder: Result<Option<RunHolder>, ToolError>,
    read: Result<JournalRead, ToolError>,
    rows: RefCell<Vec<JournalRow>>,
    times: std::cell::Cell<u64>,
    append_error: Option<usize>,
    append_detail: &'static str,
}
impl<'a> JournalFake<'a> {
    fn new(f: &'a Fake) -> Self {
        Self {
            f,
            dirs: Ok(GIT_DIR.into()),
            holder: Ok(None),
            read: Ok(JournalRead::new(JOURNAL, vec![], vec![])),
            rows: RefCell::new(vec![]),
            times: std::cell::Cell::new(0),
            append_error: None,
            append_detail: "cannot write X: No space left on device (os error 28)",
        }
    }
    fn run(&self) -> (Result<ItemRun, Refusal>, Vec<String>) {
        let run = RunPorts::new(self.f, self.f, self.f, self.f, self.f, self.f, self.f);
        let green = GreenPorts::new(&run, self.f);
        let pr = PrPorts::new(&green, self.f, self.f, self.f);
        let ports = JournalPorts::new(&pr, self, self, self, self);
        let mut p = vec![];
        let r = run_journaled(
            "/work/project",
            self.f.spec.id(),
            "main",
            Duration::from_secs(3),
            Duration::from_secs(30),
            &ports,
            &mut |s| {
                self.f.call(s);
                p.push(s.into());
            },
        );
        (r, p)
    }
    fn new_calls(&self) -> Vec<String> {
        self.f
            .calls()
            .into_iter()
            .filter(|s| s.starts_with("journal:"))
            .collect()
    }
    fn released(&self) {
        assert_eq!(
            self.f.calls().last().map(String::as_str),
            Some("journal:release")
        );
        assert_eq!(self.f.count("journal:release"), 1);
    }
}
impl VcsDirs for JournalFake<'_> {
    fn git_dir(&self) -> Result<PathBuf, ToolError> {
        self.f.call("journal:git_dir");
        self.dirs.clone()
    }
    fn common_dir(&self) -> Result<PathBuf, ToolError> {
        self.f.call("journal:common_dir");
        Ok(COMMON.into())
    }
}
impl WallClock for JournalFake<'_> {
    fn now(&self) -> Timestamp {
        self.f.call("journal:now");
        let n = self.times.get() + 1;
        self.times.set(n);
        t(n)
    }
}
impl RunLock for JournalFake<'_> {
    fn acquire(
        &self,
        git_dir: &std::path::Path,
        item: &str,
        since: Timestamp,
    ) -> Result<Option<RunHolder>, ToolError> {
        assert_eq!(git_dir, std::path::Path::new(GIT_DIR));
        assert_eq!(item, self.f.spec.id());
        assert_eq!(since, t(1));
        self.f.call("journal:acquire");
        self.holder.clone()
    }
    fn release(&self) {
        self.f.call("journal:release");
    }
}
impl Journal for JournalFake<'_> {
    fn open(&self, dir: &std::path::Path) -> Result<JournalRead, ToolError> {
        assert_eq!(dir, std::path::Path::new(COMMON));
        self.f.call("journal:open");
        self.read.clone()
    }
    fn append(&self, row: &JournalRow) -> Result<(), ToolError> {
        let n = self.rows.borrow().len();
        self.f.call(&format!("journal:append:{n}"));
        self.rows.borrow_mut().push(row.clone());
        if self.append_error == Some(n) {
            Err(fail("journal append", self.append_detail))
        } else {
            Ok(())
        }
    }
}
fn same_result(a: Result<ItemRun, Refusal>, b: Result<ItemRun, Refusal>) {
    match (a, b) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a.item(), b.item());
            assert_eq!(a.branch(), b.branch());
            assert_eq!(a.lock(), b.lock());
            assert_eq!(a.number(), b.number());
            assert_eq!(a.url(), b.url());
            assert_eq!(a.head(), b.head());
            assert_eq!(a.merge_commit(), b.merge_commit());
        }
        (Err(a), Err(b)) => assert_eq!(a, b),
        (a, b) => panic!("journaled {a:?}, twin {b:?}"),
    }
}
fn twin(j: &JournalFake<'_>, old: &Fake) -> Vec<String> {
    let (r, p) = j.run();
    let (old_r, old_p) = old.item_run();
    same_result(r, old_r);
    assert_eq!(p, old_p);
    let calls: Vec<_> =
        j.f.calls()
            .into_iter()
            .filter(|s| !s.starts_with("journal:"))
            .collect();
    assert_eq!(calls, old.calls());
    p
}
fn s(item: &str, phase: Phase, n: u32, role: &Role, at: u64) -> JournalRow {
    JournalRow::Start(AttemptStart::new(
        AttemptKey::new(item, phase, n),
        role,
        t(at),
        "none",
    ))
}
fn e(
    item: &str,
    phase: Phase,
    n: u32,
    at: u64,
    result: AttemptResult,
    end: Option<&SessionEnd>,
) -> JournalRow {
    let e = AttemptEnd::new(AttemptKey::new(item, phase, n), t(at), result);
    JournalRow::End(if let Some(end) = end {
        e.with_session(end)
    } else {
        e
    })
}
fn red_end(end: &SessionEnd, commit: bool) -> JournalRow {
    let row = AttemptEnd::new(
        AttemptKey::new("002", Phase::Red, 1),
        t(3),
        AttemptResult::Ok,
    )
    .with_session(end)
    .with_lock(LOCK);
    JournalRow::End(if commit {
        row.with_red_commit(sha(R))
    } else {
        row
    })
}
fn green_start() -> JournalRow {
    JournalRow::Start(
        AttemptStart::new(
            AttemptKey::new("002", Phase::Green, 1),
            &claude(),
            t(4),
            "none",
        )
        .with_lock(LOCK)
        .with_red_commit(sha(R)),
    )
}
fn between(f: &Fake, left: &str, middle: &str, right: &str) {
    let c = f.calls();
    assert!(
        at(&c, left, 0) < at(&c, middle, 0),
        "{left} before {middle}: {c:?}"
    );
    let start = at(&c, middle, 0);
    assert!(
        c.iter().skip(start + 1).any(|s| s == right),
        "{right} after {middle}: {c:?}"
    );
}

#[allow(dead_code)]
#[path = "fixtures/resume_contract.rs"]
mod contract;
use std::path::Path;
const B: &str = "item/002-rounds-and-sha";
const F: &str = "/work/project/.git/worktrees/wt/orq/session.json";
struct Probe<'a> {
    f: &'a Fake,
    result: Result<Option<LiveSession>, ToolError>,
}
impl SessionProbe for Probe<'_> {
    fn running(&self, dir: &Path) -> Result<Option<LiveSession>, ToolError> {
        assert_eq!(dir, Path::new(GIT_DIR));
        self.f.call(&format!("probe:{}", dir.display()));
        self.result.clone()
    }
}
fn resume(
    j: &JournalFake<'_>,
    result: Result<Option<LiveSession>, ToolError>,
) -> (Result<ItemRun, Refusal>, Vec<String>) {
    let f = j.f;
    let run = RunPorts::new(f, f, f, f, f, f, f);
    let green = GreenPorts::new(&run, f);
    let pr = PrPorts::new(&green, f, f, f);
    let journal = JournalPorts::new(&pr, j, j, j, j);
    let probe = Probe { f, result };
    let ports = ResumePorts::new(&journal, &probe);
    let mut p = vec![];
    let r = run_resumable(
        "/work/project",
        f.spec.id(),
        "main",
        Duration::from_secs(3),
        Duration::from_secs(30),
        &ports,
        &mut |s| {
            f.call(s);
            p.push(s.into());
        },
    );
    (r, p)
}
fn set_rows(j: &mut JournalFake<'_>, rows: Vec<JournalRow>) {
    j.read = Ok(JournalRead::new(JOURNAL, rows, vec![]));
}
fn interrupted(row: &JournalRow, n: u64) -> JournalRow {
    let JournalRow::Start(start) = row else {
        panic!("start expected")
    };
    JournalRow::End(AttemptEnd::interrupted(start, t(n)))
}
fn notice(phase: &str, n: u32, id: &str) -> String {
    format!(
        "{me}: journal: {phase} attempt {n} of item {id} was left open; recorded as interrupted",
        me = me!()
    )
}
fn only_old(calls: Vec<String>) -> Vec<String> {
    calls
        .into_iter()
        .filter(|s| !s.starts_with("journal:") && !s.starts_with("probe:"))
        .collect()
}
fn requests_in_git_dir(f: &Fake) {
    assert!(!f.requests.borrow().is_empty());
    for req in f.requests.borrow().iter() {
        assert_eq!(req.session_dir(), Some(Path::new(GIT_DIR)));
    }
}
fn no_phase(f: &Fake, j: &JournalFake<'_>) {
    for name in [
        "run",
        "create_branch",
        "brief:Red",
        "brief:Green",
        "red",
        "stage_all",
        "pr",
    ] {
        assert_eq!(f.count(name), 0, "{name}");
    }
    assert!(!f.calls().iter().any(|s| s.starts_with("commit:")));
    assert!(j.rows.borrow().is_empty());
    j.released();
}
fn resumed_green() -> Fake {
    let mut f = behavior(0);
    f.branches = queue(paths(&[B, B]));
    f.dirty = queue(vec![vec![], vec![]]);
    f.committed = queue(vec![paths(&[LOCK, TEST])]);
    f.status = queue(vec![
        Ok(ProjectStatus::new(B, &[LOCK])),
        Ok(ProjectStatus::new(B, &[LOCK])),
        Ok(ProjectStatus::new(B, &[])),
    ]);
    f.sessions = queue(vec![Ok(SessionEnd::new(Some(0), false))]);
    f
}
fn resumed_pr(mechanical_lane: bool) -> Fake {
    let mut f = if mechanical_lane {
        mechanical()
    } else {
        behavior(0)
    };
    let b = f.branch();
    f.branches = queue(vec![b.clone()]);
    f.dirty = queue(vec![vec![]]);
    f.committed = queue(vec![if mechanical_lane {
        paths(&["README.md"])
    } else {
        paths(&[LOCK, TEST, "crates/demo/src/green.rs"])
    }]);
    f.status = queue(vec![
        Ok(ProjectStatus::new(&b, &[])),
        Ok(ProjectStatus::new(&b, &[])),
    ]);
    f.heads = queue(vec![Ok(H.into())]);
    f
}
#[test] // AC 4
fn fresh_run_matches_journaled_twin_with_one_probe_and_session_dirs() {
    for behavior_lane in [false, true] {
        let setup = || {
            if behavior_lane {
                behavior(0)
            } else {
                mechanical()
            }
        };
        let f = setup();
        let old = setup();
        let j = JournalFake::new(&f);
        let twin = JournalFake::new(&old);
        let (r, p) = resume(&j, Ok(None));
        let (rr, pp) = twin.run();
        same_result(r, rr);
        assert_eq!(p, pp);
        assert_eq!(only_old(f.calls()), only_old(old.calls()));
        assert_eq!(*j.rows.borrow(), *twin.rows.borrow());
        let mut want = old.calls();
        let at = at(&want, "journal:open", 0) + 1;
        want.insert(at, format!("probe:{GIT_DIR}"));
        assert_eq!(f.calls(), want);
        requests_in_git_dir(&f);
        assert!(
            old.requests
                .borrow()
                .iter()
                .all(|r| r.session_dir().is_none())
        );
        j.released();
    }
}
#[test] // AC 5
fn closes_open_attempts_after_checkout_before_briefs_or_branch_creation() {
    for n in 0..4 {
        let mut f = if n == 1 { behavior(0) } else { mechanical() };
        if n == 3 {
            f.branches = queue(paths(&["item/old"]));
        }
        let mut j = JournalFake::new(&f);
        let rows = if n == 1 {
            vec![s("002", Phase::Red, 1, &codex(), 1)]
        } else {
            vec![
                s("901", Phase::Green, 1, &claude(), 1),
                s("902", Phase::Green, 4, &claude(), 1),
                s("901", Phase::Green, 2, &claude(), 1),
                e("901", Phase::Green, 2, 1, AttemptResult::Refused, None),
            ]
        };
        set_rows(&mut j, rows.clone());
        if n == 2 {
            j.append_error = Some(0);
            j.append_detail = "cannot write X: boom";
        }
        let (r, p) = resume(&j, Ok(None));
        if n == 3 {
            let mut old = mechanical();
            old.branches = queue(paths(&["item/old"]));
            assert_eq!(r.unwrap_err(), JournalFake::new(&old).run().0.unwrap_err());
            assert!(p.is_empty());
            assert!(j.rows.borrow().is_empty());
        } else {
            assert_eq!(
                j.rows.borrow().first(),
                Some(&interrupted(&rows[0], 2)),
                "subcase {n}: close the open attempt first"
            );
            if n == 2 {
                assert_eq!(
                    r.unwrap_err(),
                    Refusal::new(
                        me!(),
                        "journal append failed",
                        "cannot write X: boom",
                        "fix what journal append reported, then run again"
                    )
                );
                assert!(p.is_empty());
                assert_eq!(j.rows.borrow().len(), 1);
                assert_eq!(f.count("create_branch"), 0);
                assert_eq!(f.count("run"), 0);
            } else {
                let old = if n == 1 { behavior(0) } else { mechanical() };
                let (rr, pp) = JournalFake::new(&old).run();
                same_result(r, rr);
                let mut want = vec![notice(if n == 1 { "red" } else { "green" }, 1, f.spec.id())];
                want.extend(pp);
                assert_eq!(p, want);
                between(
                    &f,
                    "branch_exists",
                    "journal:append:0",
                    if n == 1 { "brief:Red" } else { "create_branch" },
                );
                if n == 1 {
                    // The next RED is numbered 2, and all new timestamps move by one.
                    let mut want = Vec::new();
                    want.push(interrupted(&rows[0], 2));
                    want.push(s("002", Phase::Red, 2, &codex(), 3));
                    let mut re = AttemptEnd::new(
                        AttemptKey::new("002", Phase::Red, 2),
                        t(4),
                        AttemptResult::Ok,
                    )
                    .with_session(&SessionEnd::new(Some(0), false))
                    .with_lock(LOCK)
                    .with_red_commit(sha(R));
                    want.push(JournalRow::End(re.clone()));
                    want.push(JournalRow::Start(
                        AttemptStart::new(
                            AttemptKey::new("002", Phase::Green, 1),
                            &claude(),
                            t(5),
                            "none",
                        )
                        .with_lock(LOCK)
                        .with_red_commit(sha(R)),
                    ));
                    re = AttemptEnd::new(
                        AttemptKey::new("002", Phase::Green, 1),
                        t(6),
                        AttemptResult::Ok,
                    )
                    .with_session(&SessionEnd::new(Some(0), false));
                    want.push(JournalRow::End(re));
                    assert_eq!(*j.rows.borrow(), want);
                } else {
                    assert_eq!(
                        *j.rows.borrow(),
                        vec![
                            interrupted(&rows[0], 2),
                            s("901", Phase::Green, 3, &claude(), 3),
                            e(
                                "901",
                                Phase::Green,
                                3,
                                4,
                                AttemptResult::Ok,
                                Some(&session())
                            )
                        ]
                    );
                }
            }
        }
        j.released();
    }
}
#[test] // AC 6
fn repeated_dirty_resume_closes_once_and_live_probe_writes_nothing() {
    let start = s("901", Phase::Green, 1, &claude(), 1);
    let mut first_refusal = None;
    for n in 0..3 {
        let mut f = mechanical();
        f.branches = queue(paths(&[BRANCH]));
        f.dirty = queue(vec![paths(&["README.md"])]);
        let mut j = JournalFake::new(&f);
        let mut rows = vec![start.clone()];
        if n == 1 {
            rows.push(interrupted(&start, 2));
        }
        set_rows(&mut j, rows);
        let (r, p) = resume(
            &j,
            if n == 2 {
                Ok(Some(LiveSession::new(4242, F)))
            } else {
                Ok(None)
            },
        );
        if n == 0 {
            let want = contract::refusal("dirty", "901", BRANCH, "", 1, "README.md");
            assert_eq!(r.unwrap_err(), want);
            first_refusal = Some(want);
            assert_eq!(*j.rows.borrow(), [interrupted(&start, 2)]);
            assert_eq!(p, [notice("green", 1, "901")]);
        } else {
            assert!(j.rows.borrow().is_empty());
            assert!(p.is_empty());
            if n == 1 {
                assert_eq!(r.unwrap_err(), first_refusal.clone().unwrap());
            } else {
                assert_eq!(r.unwrap_err(), live_refusal());
            }
        }
        assert_eq!(f.count("run"), 0);
        j.released();
    }
}
fn live_refusal() -> Refusal {
    Refusal::new(
        me!(),
        concat!(
            "a session of an earlier ",
            me!(),
            " run may still run (process group 4242)"
        ),
        &format!(
            "that run ended without stopping its session (for example kill -9), and the session may still change the checkout; {F} names the group"
        ),
        &format!(
            "check it with pgrep -l -g 4242; once it has ended, or after you stop it with kill -TERM -- -4242, run {me} run again; if pgrep lists no agent session there (the number was reused), empty {F} first",
            me = me!()
        ),
    )
}
#[test] // AC 7
fn probe_live_and_error_refuse_before_root_without_appending() {
    for n in 0..2 {
        let f = mechanical();
        let j = JournalFake::new(&f);
        let result = if n == 0 {
            Ok(Some(LiveSession::new(4242, F)))
        } else {
            Err(fail("session file", "cannot read X: boom"))
        };
        let (r, p) = resume(&j, result);
        assert_eq!(
            r.unwrap_err(),
            if n == 0 {
                live_refusal()
            } else {
                Refusal::new(
                    me!(),
                    "session file failed",
                    "cannot read X: boom",
                    "fix what session file reported, then run again",
                )
            }
        );
        assert!(p.is_empty());
        assert!(j.rows.borrow().is_empty());
        assert_eq!(f.count("root"), 0);
        assert_eq!(f.count(&format!("probe:{GIT_DIR}")), 1);
        j.released();
    }
}
#[test] // AC 8
fn checkout_existing_branch_requires_switch_and_other_branch_keeps_refusal() {
    for n in 0..2 {
        let setup = || {
            let mut f = mechanical();
            if n == 0 {
                f.exists = true;
            } else {
                f.branches = queue(paths(&["item/old"]));
            }
            f
        };
        let f = setup();
        let old = setup();
        let j = JournalFake::new(&f);
        let (r, p) = resume(&j, Ok(None));
        let (rr, _) = JournalFake::new(&old).run();
        if n == 0 {
            assert_eq!(
                r.unwrap_err(),
                Refusal::new(
                    me!(),
                    &format!("branch {BRANCH} already exists, and main is checked out"),
                    concat!(me!(), " run resumes an item only on its own branch"),
                    &format!(
                        "git switch {BRANCH}, then run {me} run again; or start over with git branch -D {BRANCH} (this drops any commit on it)",
                        me = me!()
                    )
                )
            );
        } else {
            assert_eq!(r.unwrap_err(), rr.unwrap_err());
        }
        assert_eq!(only_old(f.calls()), only_old(old.calls()));
        assert!(p.is_empty());
        no_phase(&f, &j);
    }
}
#[test] // AC 9
fn resumed_red_rebuilds_item_without_creating_branch_and_numbers_attempt_two() {
    let mut f = behavior(0);
    f.branches = queue(paths(&[B, B, B]));
    f.committed = queue(vec![vec![], vec![], paths(&[LOCK, TEST])]);
    f.status = queue(vec![
        Ok(ProjectStatus::new(B, &[])),
        Ok(ProjectStatus::new(B, &[])),
        Ok(ProjectStatus::new(B, &[LOCK])),
        Ok(ProjectStatus::new(B, &[])),
    ]);
    let mut j = JournalFake::new(&f);
    let start = s("002", Phase::Red, 1, &codex(), 1);
    set_rows(&mut j, vec![start.clone()]);
    let (r, p) = resume(&j, Ok(None));
    let old = behavior(0);
    let twin = JournalFake::new(&old);
    let (rr, pp) = twin.run();
    same_result(r, rr);
    let mut want = vec![
        notice("red", 1, "002"),
        concat!(me!(), ": item 002: A title").into(),
        format!("{me}: resuming item 002 at red on {B}", me = me!()),
    ];
    want.extend(pp[2..].iter().cloned());
    assert_eq!(p, want);
    let mut expected = vec![interrupted(&start, 2)];
    for row in twin.rows.borrow().iter() {
        expected.push(match row {
            JournalRow::Start(s) => {
                let key = s.key();
                let mut v = AttemptStart::new(
                    AttemptKey::new(
                        "002",
                        key.phase(),
                        if key.phase() == Phase::Red { 2 } else { 1 },
                    ),
                    s.role(),
                    Timestamp::from_unix_millis(s.at().unix_millis() + 1),
                    "none",
                );
                if key.phase() == Phase::Green {
                    v = v.with_lock(LOCK).with_red_commit(sha(R));
                }
                JournalRow::Start(v)
            }
            JournalRow::End(e) => {
                let phase = e.key().phase();
                let mut v = AttemptEnd::new(
                    AttemptKey::new("002", phase, if phase == Phase::Red { 2 } else { 1 }),
                    Timestamp::from_unix_millis(e.at().unix_millis() + 1),
                    AttemptResult::Ok,
                )
                .with_session(&SessionEnd::new(Some(0), false));
                if phase == Phase::Red {
                    v = v.with_lock(LOCK).with_red_commit(sha(R));
                }
                JournalRow::End(v)
            }
            _ => panic!("unexpected row kind"),
        });
    }
    assert_eq!(*j.rows.borrow(), expected);
    assert_eq!(f.count("create_branch"), 0);
    for name in ["brief:Red", "brief:Green"] {
        assert_eq!(f.count(name), 1);
        assert!(at(&f.calls(), name, 0) < at(&f.calls(), "run", 0));
    }
    between(&f, "journal:append:0", "changed_paths", "changed_since");
    let calls = f.calls();
    let begin = at(&calls, "changed_paths", 0);
    assert_eq!(
        &calls[begin..begin + 4],
        paths(&[
            "changed_paths",
            "changed_since",
            "status",
            "changed_by_head"
        ])
    );
    assert!(begin + 3 < at(&calls, concat!(me!(), ": item 002: A title"), 0));
    requests_in_git_dir(&f);
    j.released();
}
#[test] // AC 10
fn resumed_green_uses_red_head_next_attempt_and_current_vendor() {
    for n in 0..3 {
        let mut f = resumed_green();
        if n == 2 {
            f.roles.as_mut().unwrap().as_mut().unwrap().green = Some(codex());
        }
        let mut j = JournalFake::new(&f);
        let rows = if n == 1 {
            vec![
                s("002", Phase::Red, 1, &codex(), 1),
                e("002", Phase::Red, 1, 1, AttemptResult::Ok, None),
                s("002", Phase::Green, 1, &claude(), 1),
            ]
        } else {
            vec![s("002", Phase::Red, 1, &codex(), 1)]
        };
        let start = rows.last().unwrap().clone();
        set_rows(&mut j, rows);
        let (r, p) = resume(&j, Ok(None));
        let mut old = behavior(0);
        if n == 2 {
            old.roles.as_mut().unwrap().as_mut().unwrap().green = Some(codex());
        }
        let (rr, pp) = JournalFake::new(&old).run();
        same_result(r, rr);
        let mut want = vec![
            notice(if n == 1 { "green" } else { "red" }, 1, "002"),
            concat!(me!(), ": item 002: A title").into(),
            format!("{me}: resuming item 002 at green on {B}", me = me!()),
        ];
        let i = pp
            .iter()
            .position(|s| s.starts_with(concat!(me!(), ": green started:")))
            .unwrap();
        want.extend(pp[i..].iter().cloned());
        assert_eq!(p, want, "subcase {n}");
        let role = if n == 2 { codex() } else { claude() };
        let attempt = if n == 1 { 2 } else { 1 };
        assert_eq!(
            *j.rows.borrow(),
            [
                interrupted(&start, 2),
                JournalRow::Start(
                    AttemptStart::new(
                        AttemptKey::new("002", Phase::Green, attempt),
                        &role,
                        t(3),
                        "none"
                    )
                    .with_lock(LOCK)
                    .with_red_commit(sha(R))
                ),
                e(
                    "002",
                    Phase::Green,
                    attempt,
                    4,
                    AttemptResult::Ok,
                    Some(&SessionEnd::new(Some(0), false))
                ),
            ]
        );
        assert_eq!(f.count("run"), 1);
        for name in ["brief:Red", "red", "create_branch"] {
            assert_eq!(f.count(name), 0);
        }
        let reqs = f.requests.borrow();
        assert_eq!(reqs[0].phase(), Phase::Green);
        assert_eq!(reqs[0].role(), &role);
        let calls = f.calls();
        let i = at(&calls, "changed_paths", 0);
        assert_eq!(
            &calls[i..i + 5],
            paths(&[
                "changed_paths",
                "changed_since",
                "status",
                &format!("is_committed:{LOCK}"),
                "changed_by_head"
            ])
        );
        requests_in_git_dir(&f);
        j.released();
    }
}
#[test] // AC 11
fn resumed_pr_reuses_lookup_handles_merged_and_mechanical_without_sessions() {
    for n in 0..6 {
        let f_lane = n == 5;
        let mut f = resumed_pr(f_lane);
        f.lookup = queue(match n {
            0 | 5 => vec![Ok(None), Ok(Some(pr(PrState::Open, H, None)))],
            1 => vec![Ok(Some(pr(PrState::Open, H, None)))],
            2 => vec![Ok(Some(pr(PrState::Merged, H, Some(M))))],
            3 => vec![Ok(Some(pr(PrState::Merged, H, None)))],
            _ => vec![Ok(Some(pr(PrState::Closed, H, None)))],
        });
        if n == 3 {
            f.views = queue(vec![Ok(pr(PrState::Merged, H, Some(M)))]);
        }
        let mut j = JournalFake::new(&f);
        if f_lane {
            set_rows(
                &mut j,
                vec![
                    s("901", Phase::Green, 1, &claude(), 1),
                    e("901", Phase::Green, 1, 1, AttemptResult::Ok, None),
                ],
            );
        }
        let (r, p) = resume(&j, Ok(None));
        let old = if f_lane { mechanical() } else { behavior(0) };
        let (rr, pp) = JournalFake::new(&old).run();
        let mut want = vec![
            format!("{me}: item {}: {}", f.spec.id(), f.spec.title(), me = me!()),
            format!(
                "{me}: resuming item {} at pr on {}",
                f.spec.id(),
                f.branch(),
                me = me!()
            ),
        ];
        if n == 4 {
            let e = r.unwrap_err();
            assert_eq!(
                e,
                Refusal::new(
                    me!(),
                    &format!("PR #13 for {B} is closed, not open"),
                    concat!(
                        me!(),
                        " waits for the merge only on an open PR whose CI and review it read"
                    ),
                    // Item 157 (E41): a closed PR never sends the person to shipcraft pr.
                    &format!(
                        "decide whether the item goes on: to go on, reopen PR #13 (gh pr reopen 13) and run shipmaster run again; else start the item over as AGENTS.md says; never run shipcraft pr on {B} now: it would open a second PR"
                    )
                )
            );
            assert_eq!(p, want);
        } else {
            same_result(r, rr);
            let offset = match n {
                0 | 5 => pp
                    .iter()
                    .position(|s| s.starts_with(concat!(me!(), ": shipcraft pr started:")))
                    .unwrap(),
                1 => pp.len() - 6,
                2 => pp.len() - 2,
                _ => pp.len() - 3,
            };
            want.extend(pp[offset..].iter().cloned());
            assert_eq!(p, want, "subcase {n}");
        }
        assert_eq!(f.count("pr"), usize::from(n == 0 || n == 5));
        assert_eq!(
            f.count("pull_request"),
            if n == 0 || n == 5 { 2 } else { 1 }
        );
        if n == 0 || n == 5 {
            assert_eq!(*f.pr_args.borrow(), *old.pr_args.borrow());
        }
        if n == 2 {
            for name in ["statuses", "pull_request_number", "sleep"] {
                assert_eq!(f.count(name), 0);
            }
        }
        if n == 3 {
            assert_eq!(f.count("statuses"), 0);
            assert_eq!(f.count("pull_request_number"), 1);
        }
        if f_lane {
            assert_eq!(f.count("changed_by_head"), 0);
            assert!(!f.calls().iter().any(|s| s.starts_with("is_committed:")));
        }
        assert_eq!(f.count("run"), 0);
        assert!(j.rows.borrow().is_empty());
        j.released();
    }
}
#[test] // AC 12
fn refused_decisions_start_nothing_and_clean_mechanical_resume_runs_session() {
    for n in 0..8 {
        let mechanical_lane = n >= 5;
        let mut f = if mechanical_lane {
            mechanical()
        } else {
            behavior(0)
        };
        let b = f.branch();
        f.branches = queue(vec![b.clone()]);
        let (dirty, committed, open, head, kind) = match n {
            0 => (vec!["notes.txt"], vec![], vec![], vec![LOCK], "dirty"),
            1 => (
                vec![LOCK, TEST],
                vec![],
                vec![LOCK],
                vec![LOCK],
                "uncommitted",
            ),
            2 => (
                vec![],
                vec![LOCK, TEST, "crates/demo/src/wip.rs"],
                vec![LOCK],
                vec!["crates/demo/src/wip.rs"],
                "after_red",
            ),
            3 => (
                vec![],
                vec![LOCK, TEST, "README.md"],
                vec![],
                vec!["README.md"],
                "after_close",
            ),
            4 => (vec![], vec![TEST], vec![], vec![LOCK], "no_lock"),
            5 => (vec![], vec!["README.md"], vec![], vec![LOCK], "unjudged"),
            6 => (vec![], vec![LOCK], vec![], vec![LOCK], "mechanical_locks"),
            _ => (vec![], vec![], vec![], vec![LOCK], ""),
        };
        f.dirty = queue(vec![paths(&dirty)]);
        f.committed = queue(vec![paths(&committed)]);
        f.head_paths = paths(&head);
        f.status = queue(vec![
            Ok(ProjectStatus::new(&b, &open)),
            Ok(ProjectStatus::new(&b, &open)),
        ]);
        if n == 7 {
            f.branches = queue(paths(&[BRANCH, BRANCH]));
            f.dirty = queue(vec![vec![], vec![]]);
            f.committed = queue(vec![vec![], paths(&["README.md"])]);
            f.status = queue(vec![
                Ok(ProjectStatus::new(BRANCH, &[])),
                Ok(ProjectStatus::new(BRANCH, &[])),
                Ok(ProjectStatus::new(BRANCH, &[])),
            ]);
        }
        let j = JournalFake::new(&f);
        let (r, p) = resume(&j, Ok(None));
        if n == 7 {
            let old = mechanical();
            let (rr, pp) = JournalFake::new(&old).run();
            same_result(r, rr);
            let mut want = vec![
                concat!(me!(), ": item 901: Fix a word").into(),
                format!("{me}: resuming item 901 at green on {BRANCH}", me = me!()),
                concat!(
                    me!(),
                    ": mechanical lane: no RED and no lock; the green session makes the change"
                )
                .into(),
            ];
            want.extend(pp[3..].iter().cloned());
            assert_eq!(p, want);
            assert!(at(&f.calls(), "head", 0) < at(&f.calls(), "run", 0));
            requests_in_git_dir(&f);
            j.released();
        } else {
            let facts = BranchFacts::new(if mechanical_lane {
                Lane::Mechanical
            } else {
                Lane::Behavior
            })
            .with_dirty(&dirty)
            .with_committed(&committed)
            .with_open_locks(&open)
            .with_in_head(if committed.contains(&LOCK) {
                &[LOCK]
            } else {
                &[]
            })
            .with_head_changed(&head);
            let want = resume_at(f.spec.id(), "main", &b, &facts);
            assert_eq!(
                want,
                Err(contract::refusal(
                    kind,
                    f.spec.id(),
                    &b,
                    LOCK,
                    dirty.len(),
                    dirty.first().copied().unwrap_or("")
                ))
            );
            assert_eq!(r.unwrap_err(), want.unwrap_err(), "subcase {n}: {kind}");
            assert!(p.is_empty());
            no_phase(&f, &j);
        }
    }
}

#[test]
fn a_rerun_that_meets_a_merged_or_closed_pr_never_advises_shipcraft_pr() {
    const X: &str = "cccccccccccccccccccccccccccccccccccccccc";
    for (state, head, merge, label, next) in [
        (
            PrState::Merged,
            X,
            Some(M),
            "merged",
            format!(
                "PR #13 was merged at {X}: if you want the work of HEAD {H} that it did not take, keep it with git branch kept/002-bbbbbbbbbbbb {H} for a new item; then remove the item's worktree and end the item with shipmaster close <queue file> <project> 002 --pr=13; never run shipcraft pr on {B} now: it would open a second PR"
            ),
        ),
        (
            PrState::Closed,
            H,
            None,
            "closed",
            format!(
                "decide whether the item goes on: to go on, reopen PR #13 (gh pr reopen 13) and run shipmaster run again; else start the item over as AGENTS.md says; never run shipcraft pr on {B} now: it would open a second PR"
            ),
        ),
    ] {
        let mut f = resumed_pr(false);
        f.lookup = queue(vec![Ok(Some(pr(state, head, merge)))]);
        let j = JournalFake::new(&f);
        let (r, p) = resume(&j, Ok(None));
        let e = r.unwrap_err();
        assert_eq!(
            e,
            Refusal::new(
                me!(),
                &format!("PR #13 for {B} is {label}, not open"),
                concat!(
                    me!(),
                    " waits for the merge only on an open PR whose CI and review it read"
                ),
                &next,
            ),
            "{label}",
        );
        assert!(
            !e.next()
                .replace(&format!("never run shipcraft pr on {B} now"), "")
                .contains("shipcraft pr")
        );
        assert_eq!(f.count("pr"), 0);
        assert_eq!(f.count("statuses"), 0);
        assert_eq!(f.count("pull_request"), 1);
        assert_eq!(
            p,
            vec![
                concat!(me!(), ": item 002: A title").to_owned(),
                format!("{me}: resuming item 002 at pr on {B}", me = me!()),
            ]
        );
        j.released();
    }
}

#[test]
fn a_rerun_that_meets_a_moved_pr_head_never_advises_shipcraft_pr() {
    const X: &str = "cccccccccccccccccccccccccccccccccccccccc";
    let mut f = resumed_pr(false);
    f.lookup = queue(vec![Ok(Some(pr(PrState::Open, X, None)))]);
    let j = JournalFake::new(&f);
    let (r, _) = resume(&j, Ok(None));
    assert_eq!(
        r.unwrap_err(),
        Refusal::new(
            me!(),
            &format!("PR #13 head {X} is not HEAD {H} of {B}"),
            concat!(
                me!(),
                " reads CI and review only for the commit whose lock closed"
            ),
            &format!(
                "look at PR #13 first: its head {X} is not HEAD {H} of {B}; if {X} holds work that {H} does not, put the two together by hand; once PR #13 is merged, remove the item's worktree and end the item with shipmaster close <queue file> <project> 002 --pr=13; never run shipcraft pr on {B} now: it can overwrite {X} or open a second PR"
            ),
        ),
    );
    assert_eq!(f.count("pr"), 0);
    assert_eq!(f.count("statuses"), 0);
    assert_eq!(f.count("pull_request"), 1);
    j.released();
}
