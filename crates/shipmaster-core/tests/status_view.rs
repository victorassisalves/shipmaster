//! Item 028's read-only core contract (criteria 1–9).
include!("../../shipmaster-cli/tests/fixtures/me.rs");

use AttemptResult::{Failed, Interrupted, Ok as EndOk, Refused, WrongTest};
use Phase::{Fix, Green, Red};
use shipmaster_core::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};
const T0: i64 = 1796565787120;
const SB: &str = concat!("stale base: not checked; ", me!(), " status never fetches");
fn t(delta: i64) -> Timestamp {
    Timestamp::from_unix_millis((T0 + delta).try_into().unwrap())
}
fn a(n: &[&str]) -> Areas {
    Areas::named(n)
}
fn s(i: &str, p: Phase, n: u32, d: i64) -> JournalRow {
    JournalRow::Start(AttemptStart::new(
        AttemptKey::new(i, p, n),
        &Role {
            agent: "codex".into(),
            model: None,
            effort: None,
        },
        t(d),
        "none",
    ))
}
fn e(i: &str, p: Phase, n: u32, d: i64, r: AttemptResult) -> JournalRow {
    JournalRow::End(AttemptEnd::new(AttemptKey::new(i, p, n), t(d), r))
}
fn hl(i: &str, areas: Areas, d: i64) -> ItemHolder {
    ItemHolder::new(4242, "p1", i, areas, t(d))
}
fn lock(i: &str, areas: Areas, held: bool) -> ItemLockState {
    ItemLockState::new(held, Some(hl(i, areas, 0)))
}
fn rh(dir: &str, pid: u32, i: &str) -> RunHolder {
    RunHolder::new(&format!("{dir}/orq/run.lock"))
        .with_pid(pid)
        .with_item(i)
        .with_since(t(0))
}
fn w(i: &str) -> PathBuf {
    PathBuf::from(format!("/w/p1.orq/item-{i}"))
}
fn g(i: &str) -> String {
    format!("/w/p1/.git/worktrees/item-{i}")
}
fn fail(what: &str, detail: &str) -> ToolError {
    ToolError::Failed {
        what: what.into(),
        detail: detail.into(),
    }
}
type Log = Rc<RefCell<Vec<String>>>;
struct Git {
    log: Log,
    root: Result<PathBuf, ToolError>,
    list: Result<Vec<WorktreeEntry>, ToolError>,
    branches: Result<Vec<String>, ToolError>,
    common: Result<PathBuf, ToolError>,
    dirs: BTreeMap<PathBuf, Result<PathBuf, ToolError>>,
}
impl VcsRead for Git {
    fn root(&self) -> Result<PathBuf, ToolError> {
        self.log.borrow_mut().push("root".into());
        self.root.clone()
    }
    fn current_branch(&self) -> Result<String, ToolError> {
        panic!("never expected: current_branch")
    }
    fn branch_exists(&self, _: &str) -> Result<bool, ToolError> {
        panic!("never expected: branch_exists")
    }
    fn changed_paths(&self) -> Result<Vec<String>, ToolError> {
        panic!("never expected: changed_paths")
    }
    fn changed_since(&self, _: &str) -> Result<Vec<String>, ToolError> {
        panic!("never expected: changed_since")
    }
    fn is_committed(&self, _: &str) -> Result<bool, ToolError> {
        panic!("never expected: is_committed")
    }
}
impl Worktrees for Git {
    fn list(&self) -> Result<Vec<WorktreeEntry>, ToolError> {
        self.log.borrow_mut().push("list".into());
        self.list.clone()
    }
    fn worktree_git_dir(&self, p: &Path) -> Result<PathBuf, ToolError> {
        self.log
            .borrow_mut()
            .push(format!("worktree-git-dir {}", p.display()));
        self.dirs.get(p).cloned().unwrap_or_else(|| {
            Ok(PathBuf::from(format!(
                "{}/.git/worktrees/{}",
                self.root.clone().unwrap().display(),
                p.file_name().unwrap().to_str().unwrap()
            )))
        })
    }
    fn add(&self, _: &Path, _: &str, _: Option<&str>) -> Result<(), ToolError> {
        panic!("never expected: add")
    }
    fn remove(&self, _: &Path) -> Result<(), ToolError> {
        panic!("never expected: remove")
    }
    fn delete_branch(&self, _: &str, _: &Sha) -> Result<(), ToolError> {
        panic!("never expected: delete_branch")
    }
    fn holds(&self, _: &str, _: &str) -> Result<bool, ToolError> {
        panic!("never expected: holds")
    }
}
impl VcsDirs for Git {
    fn git_dir(&self) -> Result<PathBuf, ToolError> {
        self.log.borrow_mut().push("git-dir".into());
        Ok(PathBuf::from(format!(
            "{}/.git",
            self.root.clone().unwrap().display()
        )))
    }
    fn common_dir(&self) -> Result<PathBuf, ToolError> {
        self.log.borrow_mut().push("common-dir".into());
        self.common.clone()
    }
}
impl ItemBranches for Git {
    fn item_branches(&self) -> Result<Vec<String>, ToolError> {
        self.log.borrow_mut().push("item-branches".into());
        self.branches.clone()
    }
}
struct Journal {
    log: Log,
    answer: Result<Option<JournalRead>, ToolError>,
}
impl JournalReader for Journal {
    fn read(&self, p: &Path) -> Result<Option<JournalRead>, ToolError> {
        self.log.borrow_mut().push(format!("read {}", p.display()));
        self.answer.clone()
    }
}
struct Runs {
    log: Log,
    answers: BTreeMap<String, Result<Option<RunHolder>, ToolError>>,
}
impl RunLockProbe for Runs {
    fn probe_run_lock(&self, p: &Path) -> Result<Option<RunHolder>, ToolError> {
        self.log
            .borrow_mut()
            .push(format!("run-lock {}", p.display()));
        self.answers
            .get(p.to_str().unwrap())
            .cloned()
            .unwrap_or(Ok(None))
    }
}
struct Locks {
    log: Log,
    answers: BTreeMap<String, Result<Option<ItemLockState>, ToolError>>,
}
impl ItemLocks for Locks {
    fn take(&self, _: &str, _: &str, _: &Areas, _: Timestamp) -> Result<ItemLockTake, ToolError> {
        panic!("never expected: take")
    }
    fn probe(&self, p: &str, i: &str) -> Result<Option<ItemLockState>, ToolError> {
        self.log.borrow_mut().push(format!("item-lock {p} {i}"));
        self.answers.get(i).cloned().unwrap_or(Ok(None))
    }
}
struct Items {
    log: Log,
    answers: BTreeMap<String, Result<ItemSpec, ItemError>>,
}
impl ItemSource for Items {
    fn load(&self, i: &str) -> Result<ItemSpec, ItemError> {
        self.log.borrow_mut().push(format!("load {i}"));
        self.answers
            .get(i)
            .cloned()
            .unwrap_or(Err(ItemError::NotFound { item: i.into() }))
    }
}
struct Fakes {
    git: Git,
    journal: Journal,
    runs: Runs,
    locks: Locks,
    items: Items,
    log: Log,
    name: String,
}
impl Fakes {
    fn new(name: &str) -> Self {
        let log = Rc::new(RefCell::new(vec![]));
        let p = PathBuf::from(format!("/w/{name}"));
        Self {
            git: Git {
                log: log.clone(),
                root: Ok(p.clone()),
                list: Ok(vec![WorktreeEntry::new(&p).with_branch("main")]),
                branches: Ok(vec![]),
                common: Ok(PathBuf::from(format!("{}/.git", p.display()))),
                dirs: BTreeMap::new(),
            },
            journal: Journal {
                log: log.clone(),
                answer: Ok(Some(JournalRead::new(
                    &format!("/w/{name}/.git/orq/journal.jsonl"),
                    vec![],
                    vec![],
                ))),
            },
            runs: Runs {
                log: log.clone(),
                answers: BTreeMap::new(),
            },
            locks: Locks {
                log: log.clone(),
                answers: BTreeMap::new(),
            },
            items: Items {
                log: log.clone(),
                answers: BTreeMap::new(),
            },
            log,
            name: name.into(),
        }
    }
    fn ports(&self) -> StatusPorts<'_> {
        StatusPorts::new(
            &self.git,
            &self.journal,
            &self.runs,
            &self.locks,
            &self.items,
        )
    }
    fn project(&self) -> QueueProject {
        QueueProject::new(&self.name, 2).with_path(Path::new(&format!("/w/{}", self.name)))
    }
    fn gather(&self, ids: &[&str]) -> ProjectView {
        gather_project(&self.project(), ids, &self.ports())
    }
    fn item(&mut self, i: &str, areas: Areas) {
        self.items.answers.insert(
            i.into(),
            Ok(ItemSpec::new(i, "t", Lane::Mechanical, None).with_areas(areas)),
        );
    }
    fn rows(&mut self, rows: Vec<JournalRow>) {
        self.journal.answer = Ok(Some(JournalRead::new(
            &format!("/w/{}/.git/orq/journal.jsonl", self.name),
            rows,
            vec![],
        )));
    }
    fn list(&mut self, old: &str, ids: &[&str]) {
        let mut v =
            vec![WorktreeEntry::new(Path::new(&format!("/w/{}", self.name))).with_branch(old)];
        v.extend(
            ids.iter()
                .map(|i| WorktreeEntry::new(&w(i)).with_branch(&format!("item/{i}-w"))),
        );
        self.git.list = Ok(v);
    }
    fn branches(&mut self, b: &[&str]) {
        self.git.branches = Ok(b.iter().map(|x| (*x).into()).collect());
    }
    fn count(&self, line: &str) -> usize {
        self.log
            .borrow()
            .iter()
            .filter(|x| x.as_str() == line)
            .count()
    }
}
fn ids(v: &ProjectView) -> Vec<&str> {
    v.items().iter().map(ItemStatus::id).collect()
}
fn it<'a>(v: &'a ProjectView, i: &str) -> &'a ItemStatus {
    v.items().iter().find(|x| x.id() == i).unwrap()
}
fn now(p: &str, i: &str) -> QueueEntry {
    QueueEntry::new(p, i, QueueList::Now)
}
fn spec(entries: &[QueueEntry], projects: &[QueueProject], limit: u32) -> QueueSpec {
    QueueSpec::new(
        Path::new("/q/q.toml"),
        entries,
        projects,
        QueueLimits::new(limit, 2, 1),
        &[],
    )
}
fn view(spec: &QueueSpec, projects: &[ProjectView]) -> StatusView {
    status_view(
        spec,
        projects,
        &[SlotState::free(), SlotState::free()],
        &[SlotState::free()],
    )
}
#[test] // 1
fn recorded_areas_require_a_matching_start_unless_held() {
    let areas = a(&["a"]);
    let held = ItemLockState::new(true, Some(hl("901", areas.clone(), 1000)));
    for run in [false, true] {
        assert_eq!(held_areas(Some(&held), run, &[]), Some(areas.clone()));
    }
    let free = lock("901", areas.clone(), false);
    for rows in [
        vec![s("901", Green, 1, 0)],
        vec![
            s("901", Red, 1, -1000),
            s("901", Green, 1, 1000),
            e("901", Green, 1, 1000, EndOk),
        ],
        vec![s("901", Green, 1, 1000), s("902", Green, 1, -1000)],
    ] {
        assert_eq!(held_areas(Some(&free), false, &rows), Some(areas.clone()));
    }
    for rows in [
        vec![],
        vec![s("901", Green, 1, -1000)],
        vec![s("902", Green, 1, 1000)],
    ] {
        assert_eq!(held_areas(Some(&free), false, &rows), None);
    }
    assert_eq!(
        held_areas(Some(&free), true, &[s("901", Green, 1, 1000)]),
        None
    );
    assert_eq!(
        held_areas(Some(&ItemLockState::new(true, None)), false, &[]),
        None
    );
    assert_eq!(held_areas(None, false, &[]), None);
}
#[test] // 2
fn gathers_sorted_deduplicated_facts_and_skips_held_items_run_probe() {
    let mut f = Fakes::new("p1");
    f.list("item/903-c", &["901", "902"]);
    f.git
        .list
        .as_mut()
        .unwrap()
        .push(WorktreeEntry::new(Path::new("/elsewhere/x")).with_branch("item/905-e"));
    f.branches(&["item/901-a", "item/902-b", "item/903-c", "item/904-d"]);
    f.runs
        .answers
        .insert(g("901"), Ok(Some(rh(&g("901"), 4343, "901"))));
    f.locks
        .answers
        .insert("902".into(), Ok(Some(lock("902", a(&["b"]), true))));
    for (i, areas) in [
        ("901", a(&["a"])),
        ("902", a(&["b"])),
        ("903", Areas::whole()),
        ("904", a(&["d"])),
        ("906", a(&["f"])),
    ] {
        f.item(i, areas);
    }
    let rows = vec![
        s("901", Green, 1, 0),
        s("906", Red, 1, 0),
        e("906", Red, 1, 1000, Refused),
    ];
    f.rows(rows.clone());
    let v = f.gather(&["906", "901", "904", "901"]);
    assert_eq!(v.problem(), None);
    assert_eq!(v.name(), "p1");
    assert_eq!(v.path(), Path::new("/w/p1"));
    assert_eq!(ids(&v), ["901", "902", "903", "904", "906"]);
    let i = it(&v, "901");
    assert_eq!(i.areas(), &a(&["a"]));
    assert_eq!(i.worktree(), Some(w("901").as_path()));
    assert!(!i.old_layout());
    assert_eq!(i.branches(), ["item/901-a"]);
    assert_eq!(i.item_lock(), None);
    assert_eq!(i.run_lock(), Some(&rh(&g("901"), 4343, "901")));
    assert_eq!(i.run_lock_error(), None);
    assert_eq!(i.held_areas(), None);
    assert_eq!(i.rows(), &rows[..1]);
    assert_eq!(i.item_file_error(), None);
    let i = it(&v, "902");
    assert_eq!(i.areas(), &a(&["b"]));
    assert_eq!(i.worktree(), Some(w("902").as_path()));
    assert_eq!(i.branches(), ["item/902-b"]);
    assert_eq!(i.item_lock(), Some(&lock("902", a(&["b"]), true)));
    assert_eq!(i.run_lock(), None);
    assert_eq!(i.held_areas(), Some(&a(&["b"])));
    assert!(i.rows().is_empty());
    assert!(it(&v, "903").old_layout());
    assert_eq!(it(&v, "903").worktree(), None);
    assert_eq!(it(&v, "903").branches(), ["item/903-c"]);
    assert_eq!(it(&v, "904").branches(), ["item/904-d"]);
    assert_eq!(it(&v, "906").rows(), &rows[1..]);
    let expected = ProjectFacts::new("p1")
        .with_item(
            ItemFacts::new("901")
                .with_worktree()
                .with_branch()
                .with_run_lock()
                .with_areas(a(&["a"]))
                .with_rows(&rows),
        )
        .with_item(
            ItemFacts::new("902")
                .with_worktree()
                .with_branch()
                .with_item_lock()
                .with_recorded_areas(a(&["b"]))
                .with_areas(a(&["b"])),
        )
        .with_item(ItemFacts::new("903").with_old_layout().with_branch())
        .with_item(ItemFacts::new("904").with_branch().with_areas(a(&["d"])))
        .with_item(ItemFacts::new("906").with_areas(a(&["f"])).with_rows(&rows));
    assert_eq!(v.facts(), Some(expected));
    for line in [
        "read /w/p1/.git",
        "run-lock /w/p1/.git",
        "worktree-git-dir /w/p1.orq/item-901",
        "run-lock /w/p1/.git/worktrees/item-901",
    ] {
        assert_eq!(f.count(line), 1);
    }
    assert_eq!(f.count("worktree-git-dir /w/p1.orq/item-902"), 0);
    assert_eq!(f.count(&format!("run-lock {}", g("902"))), 0);
    for i in ids(&v) {
        assert_eq!(f.count(&format!("item-lock p1 {i}")), 1);
        assert_eq!(f.count(&format!("load {i}")), 1);
    }
}
#[test] // 3
fn discovers_unlisted_runs_old_layout_and_only_valid_sibling_worktrees() {
    let mut f = Fakes::new("p1");
    f.runs
        .answers
        .insert("/w/p1/.git".into(), Ok(Some(rh("/w/p1/.git", 4545, "950"))));
    let v = f.gather(&["901"]);
    assert_eq!(ids(&v), ["901", "950"]);
    let i = it(&v, "950");
    assert_eq!(i.run_lock(), Some(&rh("/w/p1/.git", 4545, "950")));
    assert!(i.areas().is_whole());
    assert_eq!(
        i.item_file_error(),
        Some("no item file docs/items/item-950-*.md")
    );
    assert_eq!(i.facts(), ItemFacts::new("950").with_run_lock());
    f.runs.answers.insert(
        "/w/p1/.git".into(),
        Ok(Some(RunHolder::new("/w/p1/.git/orq/run.lock"))),
    );
    f.list("item/903-c", &[]);
    assert_eq!(
        it(&f.gather(&["901"]), "903").run_lock(),
        Some(&RunHolder::new("/w/p1/.git/orq/run.lock"))
    );
    for holder in [
        RunHolder::new("/w/p1/.git/orq/run.lock"),
        rh("/w/p1/.git", 4545, "../x"),
    ] {
        let mut f = Fakes::new("p1");
        f.runs.answers.insert("/w/p1/.git".into(), Ok(Some(holder)));
        let v = f.gather(&["901"]);
        assert_eq!(
            v.problem(),
            Some(concat!(
                "a run holds /w/p1/.git/orq/run.lock and its holder line is not one ",
                me!(),
                " can read"
            ))
        );
        assert_eq!(v.facts(), None);
        assert_eq!(ids(&v), ["901"]);
        assert!(
            !f.log
                .borrow()
                .iter()
                .any(|x| x.starts_with("load ") || x.contains("../x"))
        );
    }
    let mut f = Fakes::new("p1");
    f.git.list.as_mut().unwrap().extend([
        WorktreeEntry::new(Path::new("/w/p1.orq/item-Bad")).with_branch("item/x"),
        WorktreeEntry::new(Path::new("/w/p1.orq/notes")).with_branch("item/y"),
        WorktreeEntry::new(&w("907")),
        WorktreeEntry::new(&w("908"))
            .with_branch("item/908-h")
            .with_prunable(),
    ]);
    let v = f.gather(&[]);
    assert_eq!(ids(&v), ["907", "908"]);
    for i in ["907", "908"] {
        assert_eq!(it(&v, i).worktree(), Some(w(i).as_path()));
    }
    assert_eq!(f.count("worktree-git-dir /w/p1.orq/item-907"), 1);
    assert_eq!(f.count("worktree-git-dir /w/p1.orq/item-908"), 0);
    assert_eq!(f.count(&format!("run-lock {}", g("908"))), 0);
}
#[test] // 4
fn unread_projects_stop_reads_but_still_probe_requested_items() {
    let problems = [
        "git rev-parse failed: x is not the top folder",
        "git is not installed or not on PATH",
        "w",
        "git worktree list listed no worktree",
        "/w/p1 is a linked worktree of /w/main; list the main checkout in the queue file",
        "git for-each-ref failed: boom",
        "git rev-parse failed: c",
        concat!(
            "the attempt journal cannot be read: written by a newer ",
            me!()
        ),
        concat!(
            "the attempt journal /w/p1/.git/orq/journal.jsonl has lines ",
            me!(),
            " cannot read: 4, 9; once no ",
            me!(),
            " run is going, a person fixes or removes those lines"
        ),
        "run lock failed: cannot read /w/p1/.git/orq/run.lock: not a regular file",
        "the queue file gives no path for project p1",
    ];
    for (n, problem) in problems.iter().enumerate() {
        let mut f = Fakes::new("p1");
        match n {
            0 => f.git.root = Err(fail("git rev-parse", "x is not the top folder")),
            1 => {
                f.git.root = Err(ToolError::Missing {
                    program: "git".into(),
                })
            }
            2 => f.git.root = Err(ToolError::Refused(Refusal::new("shipcraft", "w", "y", "n"))),
            3 => f.git.list = Ok(vec![]),
            4 => {
                f.git.list = Ok(vec![
                    WorktreeEntry::new(Path::new("/w/main")).with_branch("main"),
                ])
            }
            5 => f.git.branches = Err(fail("git for-each-ref", "boom")),
            6 => f.git.common = Err(fail("git rev-parse", "c")),
            7 => f.journal.answer = Err(fail("journal", concat!("written by a newer ", me!()))),
            8 => {
                f.journal.answer = Ok(Some(JournalRead::new(
                    "/w/p1/.git/orq/journal.jsonl",
                    vec![],
                    vec![4, 9],
                )))
            }
            9 => {
                f.runs.answers.insert(
                    "/w/p1/.git".into(),
                    Err(fail(
                        "run lock",
                        "cannot read /w/p1/.git/orq/run.lock: not a regular file",
                    )),
                );
            }
            _ => (),
        };
        let v = if n == 10 {
            gather_project(&QueueProject::new("p1", 2), &["901", "901"], &f.ports())
        } else {
            f.gather(&["901", "901"])
        };
        assert_eq!(v.problem(), Some(*problem));
        assert_eq!(v.facts(), None);
        assert_eq!(ids(&v), ["901"]);
        let i = it(&v, "901");
        assert!(i.areas().is_whole());
        assert_eq!(i.item_lock(), None);
        assert_eq!(i.worktree(), None);
        assert!(!i.old_layout());
        assert!(i.branches().is_empty());
        assert!(i.rows().is_empty());
        assert_eq!(i.run_lock(), None);
        assert_eq!(i.item_file_error(), None);
        assert_eq!(f.count("item-lock p1 901"), 1);
        assert!(!f.log.borrow().iter().any(|x| x.starts_with("load ")));
        if n == 10 {
            assert_eq!(v.path(), Path::new(""));
            assert_eq!(f.log.borrow().as_slice(), ["item-lock p1 901"]);
        }
    }
}
#[test] // 5
fn item_and_lock_errors_fail_closed_without_making_the_project_unread() {
    let mut f = Fakes::new("p1");
    f.journal.answer = Ok(None);
    f.list("main", &["905"]);
    f.git
        .dirs
        .insert(w("905"), Err(fail("git rev-parse", "gone")));
    f.branches(&["item/901-a"]);
    f.items.answers.insert(
        "902".into(),
        Err(ItemError::Ambiguous {
            item: "902".into(),
            paths: vec![
                "docs/items/item-902-a.md".into(),
                "docs/items/item-902-b.md".into(),
            ],
        }),
    );
    f.items.answers.insert(
        "903".into(),
        Err(ItemError::Unreadable {
            path: "docs/items/item-903-c.md".into(),
            detail: "line 4: bad area".into(),
        }),
    );
    f.locks.answers.insert(
        "904".into(),
        Err(fail("item lock", "cannot read L: not a regular file")),
    );
    let v = f.gather(&["901", "902", "903", "904"]);
    assert_eq!(v.problem(), None);
    assert_eq!(ids(&v), ["901", "902", "903", "904", "905"]);
    for i in v.items() {
        assert!(i.areas().is_whole());
        assert!(i.rows().is_empty());
    }
    assert_eq!(
        it(&v, "901").item_file_error(),
        Some("no item file docs/items/item-901-*.md")
    );
    assert_eq!(it(&v, "901").facts(), ItemFacts::new("901").with_branch());
    assert_eq!(
        it(&v, "902").item_file_error(),
        Some("several item files: docs/items/item-902-a.md, docs/items/item-902-b.md")
    );
    assert_eq!(
        it(&v, "903").item_file_error(),
        Some("docs/items/item-903-c.md: line 4: bad area")
    );
    let i = it(&v, "904");
    assert_eq!(i.item_lock(), None);
    assert_eq!(
        i.item_lock_error(),
        Some("item lock failed: cannot read L: not a regular file")
    );
    assert_eq!(i.held_areas(), None);
    assert_eq!(i.facts(), ItemFacts::new("904").with_item_lock());
    let i = it(&v, "905");
    assert_eq!(i.run_lock(), None);
    assert_eq!(i.run_lock_error(), Some("git rev-parse failed: gone"));
    assert_eq!(i.held_areas(), None);
    assert_eq!(
        i.facts(),
        ItemFacts::new("905").with_worktree().with_run_lock()
    );
}

fn setup6() -> (QueueSpec, Vec<ProjectView>, Fakes) {
    let mut f = Fakes::new("p1");
    f.list("main", &["901", "903"]);
    for (i, ar) in [
        ("901", a(&["a"])),
        ("902", a(&["a"])),
        ("903", a(&["b"])),
        ("904", a(&["c"])),
        ("905", a(&["e"])),
        ("906", Areas::whole()),
    ] {
        f.item(i, ar);
    }
    f.locks
        .answers
        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
    f.locks
        .answers
        .insert("903".into(), Ok(Some(lock("903", a(&["b"]), false))));
    f.rows(vec![
        s("901", Green, 1, 1000),
        s("903", Green, 1, 1000),
        e("903", Green, 1, 1000, Interrupted),
    ]);
    let mut f2 = Fakes::new("p2");
    f2.item("951", a(&["x"]));
    let entries = [
        now("p1", "901"),
        now("p1", "902"),
        now("p1", "903"),
        now("p1", "905"),
        now("p1", "906"),
        now("p2", "951"),
        QueueEntry::new("p1", "904", QueueList::Next),
        QueueEntry::new("p2", "952", QueueList::Later),
    ];
    let spec = spec(&entries, &[f.project(), f2.project()], 2);
    let projects = vec![
        f.gather(&["901", "902", "903", "905", "906", "904"]),
        f2.gather(&["951", "952"]),
    ];
    (spec, projects, f)
}
fn setup7() -> (QueueSpec, Vec<ProjectView>) {
    let mut f = Fakes::new("p1");
    f.branches(&[
        "item/901-a",
        "item/902-b",
        "item/904-d",
        "item/905-e",
        "item/906-f",
        "item/907-g",
    ]);
    f.list("item/907-g", &["904", "905", "906"]);
    let mut rows = vec![];
    for (i, p, r) in [
        ("902", Green, EndOk),
        ("903", Red, Refused),
        ("904", Green, EndOk),
        ("908", Fix, Failed),
        ("909", Red, WrongTest),
    ] {
        rows.extend([s(i, p, 1, 0), e(i, p, 1, 1000, r)]);
    }
    rows.extend([
        s("905", Green, 1, 0),
        e("905", Green, 1, 0, Interrupted),
        s("905", Green, 2, 1000),
        e("905", Green, 2, 1000, Interrupted),
    ]);
    f.rows(rows);
    // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
    let journal = f.journal.answer.as_mut().unwrap().as_mut().unwrap();
    let sha = Sha::parse(&"a".repeat(40)).unwrap();
    *journal = journal.clone().with_merges(vec![(
        journal.rows().len(),
        MergeRow::new("902", t(2000), 13, sha, sha, "item/902-b", None),
    )]);
    let ids: Vec<String> = (901..=909).map(|i| i.to_string()).collect();
    for i in &ids {
        f.item(i, Areas::whole());
    }
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut f2 = Fakes::new("p2");
    f2.item("951", a(&["x"]));
    let mut entries: Vec<_> = refs.iter().map(|i| now("p1", i)).collect();
    entries.push(now("p2", "951"));
    (
        spec(&entries, &[f.project(), f2.project()], 5),
        vec![f.gather(&refs), f2.gather(&["951"])],
    )
}
fn setup8() -> (QueueSpec, Vec<ProjectView>) {
    let mut f = Fakes::new("p1");
    f.list("main", &["902"]);
    f.locks
        .answers
        .insert("902".into(), Ok(Some(lock("902", a(&["b"]), false))));
    for (i, ar) in [("901", "a"), ("902", "b"), ("903", "a")] {
        f.item(i, a(&[ar]));
    }
    f.rows(vec![
        s("902", Green, 1, 1000),
        e("902", Green, 1, 1000, Interrupted),
    ]);
    let mut f2 = Fakes::new("p2");
    f2.git.root = Err(fail("git rev-parse", "x"));
    f2.locks.answers.insert(
        "951".into(),
        Ok(Some(ItemLockState::new(
            true,
            Some(ItemHolder::new(4243, "p2", "951", Areas::whole(), t(0))),
        ))),
    );
    let entries = [
        now("p1", "901"),
        now("p1", "902"),
        now("p1", "903"),
        now("p2", "951"),
        now("p2", "952"),
    ];
    (
        spec(&entries, &[f.project(), f2.project()], 2),
        vec![f.gather(&["901", "902", "903"]), f2.gather(&["951", "952"])],
    )
}
const TEXT6: &str = concat!(
    me!(),
    r#" status of /q/q.toml
limits: work in progress 2 of 2, sessions 0 of 2, runners 0 of 1
project p1 /w/p1: work in progress 2 of 2: 901 (a), 903 (b)
project p2 /w/p2: work in progress 0 of 2
now p1 901: running (pid 4242); areas a; last green 1 started
now p1 902: waits: shares area a with item 901; areas a
now p1 903: can start (resume); areas b; last green 1 interrupted
now p1 905: waits: project limit, 2 of 2 in progress; areas e
now p1 906: waits: shares the whole project with item 901; areas *
now p2 951: waits: overall limit, 2 of 2 in progress; areas x
next p1 904: waits: not in Now; areas c
later p2 952: waits: not in Now; areas *; item file: no item file docs/items/item-952-*.md
stale base: not checked; "#,
    me!(),
    r#" status never fetches"#
);
const TEXT7: &str = concat!(
    me!(),
    r#" status of /q/q.toml
limits: work in progress 4 of 5, sessions 0 of 2, runners 0 of 1
project p1 /w/p1: work in progress 4 of 2: 904 (*), 905 (*), 906 (*), 907 (*)
project p2 /w/p2: work in progress 0 of 2
now p1 901: waits for a person: branch item/901-a exists and has no worktree; areas *
now p1 902: done; areas *; last green 1 ok
now p1 903: waits for a person: red ended refused; areas *; last red 1 refused
now p1 904: waits for a person: green ended ok; areas *; last green 1 ok
now p1 905: waits for a person: green was interrupted twice in a row; areas *; last green 2 interrupted
now p1 906: waits for a person: its worktree has no journal row; areas *
now p1 907: waits for a person: branch item/907-g is checked out in the project checkout; areas *
now p1 908: waits for a person: fix ended failed; areas *; last fix 1 failed
now p1 909: waits for a person: red ended wrong_test; areas *; last red 1 wrong_test
now p2 951: can start (fresh); areas x
stale base: not checked; "#,
    me!(),
    r#" status never fetches"#
);
const TEXT8: &str = concat!(
    me!(),
    r#" status of /q/q.toml
limits: work in progress ? of 2, sessions 0 of 2, runners 0 of 1
project p1 /w/p1: work in progress 1 of 2: 902 (b)
project p2 /w/p2: cannot be read: git rev-parse failed: x
now p1 901: waits: overall work in progress unknown, project p2 cannot be read; areas a
now p1 902: can start (resume); areas b; last green 1 interrupted
now p1 903: waits: overall work in progress unknown, project p2 cannot be read; areas a
now p2 951: running (pid 4243)
now p2 952: waits: project p2 cannot be read
stale base: not checked; "#,
    me!(),
    r#" status never fetches"#
);

#[test] // 6
fn view_explains_running_resume_area_limits_and_lists() {
    let (sp, ps, f) = setup6();
    let v = view(&sp, &ps);
    assert_eq!(v.to_string(), TEXT6);
    assert_eq!(v.wip_used(), Some(2));
    assert_eq!(v.project_wip_used("p1"), Some(2));
    assert_eq!(v.project_wip_used("p2"), Some(0));
    assert_eq!(v.project_wip_used("p9"), None);
    assert_eq!(
        v.in_progress(),
        [("p1".into(), "901".into()), ("p1".into(), "903".into())]
    );
    assert_eq!(f.count("worktree-git-dir /w/p1.orq/item-901"), 0);
}
#[test] // 7
fn view_explains_all_person_reasons_and_done() {
    let (sp, ps) = setup7();
    assert_eq!(view(&sp, &ps).to_string(), TEXT7);
}
#[test] // 8
fn unread_project_cancels_fresh_starts_without_reserving_areas_but_allows_resume() {
    let (sp, ps) = setup8();
    let v = view(&sp, &ps);
    assert_eq!(v.to_string(), TEXT8);
    assert_eq!(v.wip_used(), None);
    assert_eq!(v.project_wip_used("p1"), Some(1));
    assert_eq!(v.project_wip_used("p2"), None);
    assert_eq!(v.in_progress(), [("p1".into(), "902".into())]);
    let fs = [ps[0].facts().unwrap()];
    let plan = plan_queue_failing_closed(sp.entries(), sp.projects(), &fs, &sp.limits(), &[], true);
    assert_eq!(
        plan.starts(),
        [QueueStart::new("p1", "902", StartKind::Resume, a(&["b"]))]
    );
    assert_eq!(
        plan_queue_failing_closed(sp.entries(), sp.projects(), &fs, &sp.limits(), &[], false),
        plan_queue(sp.entries(), sp.projects(), &fs, &sp.limits(), &[])
    );
}
type EntryValues<'a> = (
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    Option<Phase>,
    Option<&'a str>,
    Option<&'a str>,
);
fn entry_values(v: &StatusView, want: &[EntryValues<'_>]) {
    assert_eq!(v.entries().len(), want.len());
    for (entry, expected) in v.entries().iter().zip(want) {
        assert_eq!(
            (
                entry.word(),
                entry.start(),
                entry.reason(),
                entry.phase(),
                entry.holder(),
                entry.area()
            ),
            *expected
        );
        let line = v
            .to_string()
            .lines()
            .find(|l| {
                l.starts_with(&format!(
                    "{} {} {}: ",
                    entry.list(),
                    entry.entry().project(),
                    entry.entry().item()
                ))
            })
            .unwrap()
            .to_owned();
        assert_eq!(
            entry.text(),
            line.split_once(": ").unwrap().1.split("; ").next().unwrap()
        );
    }
}
#[test] // 9
fn getters_slot_templates_and_repeat_reads_are_stable() {
    let (sp, ps, _) = setup6();
    let v = view(&sp, &ps);
    entry_values(
        &v,
        &[
            ("running", None, None, None, None, None),
            (
                "waits",
                None,
                Some("area_held"),
                None,
                Some("901"),
                Some("a"),
            ),
            ("can_start", Some("resume"), None, None, None, None),
            ("waits", None, Some("project_limit"), None, None, None),
            (
                "waits",
                None,
                Some("area_held"),
                None,
                Some("901"),
                Some("*"),
            ),
            ("waits", None, Some("overall_limit"), None, None, None),
            ("waits", None, Some("not_in_now"), None, None, None),
            ("waits", None, Some("not_in_now"), None, None, None),
        ],
    );
    assert_eq!(
        v.entries()
            .iter()
            .map(StatusEntry::list)
            .collect::<Vec<_>>(),
        ["now", "now", "now", "now", "now", "now", "next", "later"]
    );
    assert_eq!(v.projects()[0].wip(), 2);
    assert_eq!(v.folder(), Path::new("/q/q.toml.orq"));
    assert_eq!(v.file(), sp.file());
    assert_eq!(v.limits(), sp.limits());
    assert_eq!(v.projects(), ps);
    let (s7, p7) = setup7();
    entry_values(
        &view(&s7, &p7),
        &[
            (
                "waits_for_person",
                None,
                Some("branch_exists"),
                None,
                None,
                None,
            ),
            ("done", None, None, None, None, None),
            (
                "waits_for_person",
                None,
                Some("refused"),
                Some(Red),
                None,
                None,
            ),
            (
                "waits_for_person",
                None,
                Some("ok_end"),
                Some(Green),
                None,
                None,
            ),
            (
                "waits_for_person",
                None,
                Some("two_interrupts"),
                Some(Green),
                None,
                None,
            ),
            ("waits_for_person", None, Some("no_rows"), None, None, None),
            (
                "waits_for_person",
                None,
                Some("old_layout"),
                None,
                None,
                None,
            ),
            (
                "waits_for_person",
                None,
                Some("failed"),
                Some(Fix),
                None,
                None,
            ),
            (
                "waits_for_person",
                None,
                Some("wrong_test"),
                Some(Red),
                None,
                None,
            ),
            ("can_start", Some("fresh"), None, None, None, None),
        ],
    );
    let (s8, p8) = setup8();
    entry_values(
        &view(&s8, &p8),
        &[
            ("waits", None, Some("overall_unknown"), None, None, None),
            ("can_start", Some("resume"), None, None, None, None),
            ("waits", None, Some("overall_unknown"), None, None, None),
            ("running", None, None, None, None, None),
            ("waits", None, Some("project_unread"), None, None, None),
        ],
    );
    let sessions = [
        SlotState::held(Some(4242)).with_session_dir("/d"),
        SlotState::orphan_group(4141),
    ];
    let runners = [SlotState::unjudged(concat!(
        "cannot read /q/q.toml.orq/runner-1.lock: written by a newer ",
        me!(),
        " (v 2)"
    ))
    .with_path(Path::new("/q/q.toml.orq/runner-1.lock"))];
    let v = status_view(&sp, &ps, &sessions, &runners);
    assert_eq!(v.slots(SlotKind::Session), sessions);
    assert_eq!(v.slots(SlotKind::Runner), runners);
    assert_eq!(v.slots_used(SlotKind::Session), 2);
    assert_eq!(v.slots_used(SlotKind::Runner), 1);
    let text = v.to_string();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(
        lines[1],
        "limits: work in progress 2 of 2, sessions 2 of 2, runners 1 of 1"
    );
    assert_eq!(
        &lines[4..7],
        [
            "slot session-1: held by pid 4242; session dir /d",
            "slot session-2: kept by pid 4141, whose process group still runs",
            concat!(
                "slot runner-1: cannot be judged: cannot read /q/q.toml.orq/runner-1.lock: written by a newer ",
                me!(),
                " (v 2); file /q/q.toml.orq/runner-1.lock"
            )
        ]
    );
    let v = status_view(
        &sp,
        &ps,
        &[
            SlotState::held(None),
            SlotState::orphan_session(4141).with_session_dir("/e"),
        ],
        &[],
    );
    let text = v.to_string();
    assert_eq!(
        &text.lines().collect::<Vec<_>>()[4..6],
        [
            "slot session-1: held",
            "slot session-2: kept by pid 4141, whose session still runs; session dir /e"
        ]
    );
    assert_eq!(v.slots_used(SlotKind::Session), 2);
    assert_eq!(
        status_view(&sp, &ps, &[SlotState::held(None), SlotState::free()], &[])
            .slots_used(SlotKind::Session),
        1
    );
    let free = SlotState::free();
    assert_eq!(free.name(), "free");
    assert_eq!(
        (
            free.pid(),
            free.alive(),
            free.session_dir(),
            free.detail(),
            free.path()
        ),
        (None, None, None, None, None)
    );
    assert_eq!(SlotState::held(Some(4242)).name(), "held");
    assert_eq!(SlotState::held(Some(4242)).pid(), Some(4242));
    let o = SlotState::orphan_group(4141);
    assert_eq!(
        (o.name(), o.pid(), o.alive()),
        ("orphan", Some(4141), Some("group"))
    );
    assert_eq!(SlotState::orphan_session(4141).alive(), Some("session"));
    let u = SlotState::unjudged("d");
    assert_eq!(
        (u.name(), u.pid(), u.detail()),
        ("unjudged", None, Some("d"))
    );
    assert_eq!(
        free.with_path(Path::new("/x")).path(),
        Some(Path::new("/x"))
    );
    assert_eq!(view(&sp, &ps), view(&sp, &ps));
    assert_eq!(view(&sp, &ps).to_string(), view(&sp, &ps).to_string());
    assert_eq!(STATUS_SCHEMA, concat!(json_name!(), "-status"));
    assert_eq!(STATUS_VERSION, 1);
    assert_eq!(view(&sp, &ps).to_string().lines().last(), Some(SB));
}
