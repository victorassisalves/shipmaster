//! Item 138: pending merge evidence and safe close commands.

use AttemptResult::{Failed, Ok as EndOk, Refused, WrongTest};
use Phase::{Fix, Green, Red};
use shipmaster_core::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};
const T0: i64 = 1796565787120;
fn t(delta: i64) -> Timestamp {
    Timestamp::from_unix_millis((T0 + delta).try_into().unwrap())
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

fn w(i: &str) -> PathBuf {
    PathBuf::from(format!("/w/p1.orq/item-{i}"))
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

const LOCK: &str = "4defac81cc18";
const LOCK_PATH: &str = ".shipcraft/locks/4defac81cc18.json";
const PROGRAM: &str = "/tools/shipmaster with spaces";
struct Evidence;
impl PendingEvidence for Evidence {
    fn common_dir(&self, p: &Path) -> Result<PathBuf, ToolError> {
        Ok(p.join(".git"))
    }
    fn item_file(&self, p: &Path, i: &str) -> Option<PathBuf> {
        Some(p.join(format!("docs/items/item-{i}-w.md")))
    }
    fn is_file(&self, _: &Path) -> bool {
        true
    }
    fn modified(&self, _: &Path) -> Option<Timestamp> {
        Some(t(100_000))
    }
    fn head_text(&self, _: &Path, _: u64) -> Result<Option<String>, ToolError> {
        Ok(Some("# Item\n".into()))
    }
    fn tail_text(&self, path: &Path, _: u64) -> Result<Option<String>, ToolError> {
        if path.to_string_lossy().contains("running-907") {
            return Ok(Some("shipmaster: pr #80 https://github.com/o/r/pull/80 at 68d2538787714139583150e290eeaac5d4742506\nshipmaster: waiting for your merge of PR #80 (shipcraft merge 80, or the button on its page); shipmaster never merges\n".into()));
        }
        Ok(Some("shipmaster: pr #80 https://github.com/o/r/pull/80 at 68d2538787714139583150e290eeaac5d4742506\n".into()))
    }
}
fn work(i: &str, phase: Phase, result: AttemptResult, lock: Option<&str>) -> Vec<JournalRow> {
    let mut red = AttemptEnd::new(AttemptKey::new(i, Red, 1), t(1), EndOk);
    if let Some(lock) = lock {
        red = red.with_lock(lock);
    }
    let mut start = AttemptStart::new(
        AttemptKey::new(i, phase, 1),
        &Role {
            agent: "codex".into(),
            model: None,
            effort: None,
        },
        t(2),
        "none",
    );
    if let Some(lock) = lock {
        start = start.with_lock(lock);
    }
    if phase == Fix {
        start = start.with_fix(
            FixReason::Review,
            Sha::parse("68d2538787714139583150e290eeaac5d4742506").unwrap(),
        );
    }
    vec![
        s(i, Red, 1, 0),
        JournalRow::End(red),
        JournalRow::Start(start),
        e(i, phase, 1, 3, result),
    ]
}
fn pending(f: &Fakes, ids: &[&str]) -> (StatusView, PendingView) {
    let entries: Vec<_> = ids.iter().map(|i| now(&f.name, i)).collect();
    let spec = spec(&entries, &[f.project()], 9);
    let status = view(&spec, &[f.gather(ids)]);
    let pending = pending_view(&spec, &status, &Evidence, Path::new(PROGRAM));
    (status, pending)
}
fn delivery(state: &str, prs: Vec<PrDelivery>) -> DeliveryRead {
    DeliveryRead::new(
        vec![LockDelivery::new(LOCK, "behavior", state)],
        prs,
        vec![],
    )
}
fn merged_read() -> DeliveryRead {
    delivery("merged", vec![PrDelivery::new(21, &[LOCK], 1, 0)])
}
fn next(pr: Option<u64>, checked_out: bool) -> String {
    let pr = pr.map_or("its PR".into(), |n| format!("PR #{n}"));
    if checked_out {
        format!(
            "{pr} is already merged, by Shipcraft's record on this machine; the item is still checked out: check that checkout for unmerged work, remove the worktree yourself, or switch the project checkout back to main, then run the command, which closes the item on that record and refuses until then; do not run the item again, since that can start a new session"
        )
    } else {
        format!(
            "{pr} is already merged, by Shipcraft's record on this machine; run the command, which closes the item on that record; do not run the item again, since with no worktree it can start over with a new RED"
        )
    }
}
fn close_entry(before: &PendingEntry, after: &PendingEntry, pr: Option<u64>, checked_out: bool) {
    let merged = after
        .merged()
        .expect("the last lock is merged in Shipcraft's record");
    assert_eq!(merged.lock(), LOCK);
    assert_eq!(merged.pr(), pr);
    assert_eq!(after.action(), "close");
    assert!(after.answer_choices().is_empty());
    assert_eq!(after.next(), next(pr, checked_out));
    assert_eq!(
        after.command().unwrap().argv(),
        [PROGRAM, "close", "/q/q.toml", "p1", "901", "--from-report"]
    );
    assert_eq!(after.id(), before.id());
    assert_eq!(after.reason(), before.reason());
    assert_eq!(after.why(), before.why());
    assert_eq!(after.phase(), before.phase());
    assert_eq!(after.attempt(), before.attempt());
    assert_eq!(after.list(), before.list());
    assert_eq!(after.project(), before.project());
    assert_eq!(after.item(), before.item());
    assert_eq!(after.pr(), before.pr());
    assert_eq!(after.refusal(), before.refusal());
    assert_eq!(after.decisions(), before.decisions());
    assert_eq!(after.branches(), before.branches());
    assert_eq!(after.item_file(), before.item_file());
    assert_eq!(after.journal(), before.journal());
    assert_eq!(after.log(), before.log());
    assert_eq!(after.worktree(), before.worktree());
    assert_eq!(after.wrong_test(), before.wrong_test());
    assert_eq!(after.wrong_test_report(), before.wrong_test_report());
    assert_eq!(after.answer(), before.answer());
    assert_eq!(after.at_row(), before.at_row());
}
#[test]
fn a_merged_item_still_checked_out_is_closed_after_its_checkout() {
    for (phase, result, reason) in [
        (Fix, Refused, "refused"),
        (Green, Failed, "failed"),
        (Green, EndOk, "ok_end"),
    ] {
        for layout in ["sibling", "old", "elsewhere"] {
            let mut f = Fakes::new("p1");
            f.item("901", Areas::whole());
            f.rows(work("901", phase, result, Some(LOCK_PATH)));
            f.branches(&["item/901-w"]);
            match layout {
                "sibling" => f.list("main", &["901"]),
                "old" => f.list("item/901-w", &[]),
                _ => {
                    f.git.list.as_mut().unwrap().push(
                        WorktreeEntry::new(Path::new("/elsewhere/x")).with_branch("item/901-w"),
                    )
                }
            }
            let (status, before) = pending(&f, &["901"]);
            // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
            assert_eq!(before.entries().len(), 1, "{layout} {reason}");
            // The old-layout rule precedes ok_end and is not looked up for merges.
            let old_ok_end = layout == "old" && result == EndOk;
            assert_eq!(
                before.entries()[0].reason(),
                if old_ok_end { "old_layout" } else { reason }
            );
            assert_eq!(
                before
                    .clone()
                    .with_merges(&status, "p2", &merged_read(), Path::new(PROGRAM)),
                before
            );
            let after =
                before
                    .clone()
                    .with_merges(&status, "p1", &merged_read(), Path::new(PROGRAM));
            if old_ok_end {
                assert_eq!(after, before);
            } else {
                close_entry(&before.entries()[0], &after.entries()[0], Some(21), true);
            }
        }
    }
}
#[test]
fn with_no_checkout_the_command_closes_the_item() {
    for (phase, result) in [(Fix, Refused), (Green, Failed), (Green, EndOk)] {
        let mut f = Fakes::new("p1");
        f.item("901", Areas::whole());
        // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
        if result == EndOk {
            f.branches(&["item/901-w"]);
        }
        f.rows(work("901", phase, result, Some(LOCK_PATH)));
        let (status, before) = pending(&f, &["901"]);
        assert_eq!(before.entries().len(), 1);
        let after = before
            .clone()
            .with_merges(&status, "p1", &merged_read(), Path::new(PROGRAM));
        close_entry(&before.entries()[0], &after.entries()[0], Some(21), false);
    }
}
#[test]
fn what_is_not_known_changes_nothing() {
    for kind in [
        "open",
        "closed",
        "merge_not_observed",
        "missing-line",
        "no-lock",
        "new-red",
        "new-lock",
    ] {
        let mut f = Fakes::new("p1");
        f.item("901", Areas::whole());
        let mut rows = work(
            "901",
            Fix,
            Refused,
            (kind != "no-lock").then_some(LOCK_PATH),
        );
        if kind == "new-red" {
            rows.extend([s("901", Red, 2, 4), e("901", Red, 2, 5, Refused)]);
        }
        if kind == "new-lock" {
            let newer = ".shipcraft/locks/aaaaaaaaaaaa.json";
            rows.extend([
                s("901", Red, 2, 4),
                JournalRow::End(
                    AttemptEnd::new(AttemptKey::new("901", Red, 2), t(5), EndOk).with_lock(newer),
                ),
                JournalRow::Start(
                    AttemptStart::new(
                        AttemptKey::new("901", Green, 2),
                        &Role {
                            agent: "codex".into(),
                            model: None,
                            effort: None,
                        },
                        t(6),
                        "none",
                    )
                    .with_lock(newer),
                ),
                e("901", Green, 2, 7, Failed),
            ]);
        }
        f.rows(rows);
        let (status, before) = pending(&f, &["901"]);
        assert_eq!(before.entries().len(), 1);
        let read = if kind == "missing-line" {
            DeliveryRead::new(vec![], vec![], vec![])
        } else if ["open", "closed", "merge_not_observed"].contains(&kind) {
            delivery(kind, vec![])
        } else {
            merged_read()
        };
        assert_eq!(
            before
                .clone()
                .with_merges(&status, "p1", &read, Path::new(PROGRAM)),
            before,
            "{kind}"
        );
    }
}
#[test]
fn the_pr_is_the_one_that_holds_the_lock() {
    let mut f = Fakes::new("p1");
    f.item("901", Areas::whole());
    f.rows(work("901", Fix, Refused, Some(LOCK_PATH)));
    let (status, before) = pending(&f, &["901"]);
    for (prs, expected) in [
        (
            vec![
                PrDelivery::new(10, &["other"], 1, 0),
                PrDelivery::new(22, &["other", LOCK], 1, 0),
                PrDelivery::new(23, &[LOCK], 1, 0),
            ],
            Some(22),
        ),
        (vec![], None),
    ] {
        let after =
            before
                .clone()
                .with_merges(&status, "p1", &delivery("merged", prs), Path::new(PROGRAM));
        close_entry(&before.entries()[0], &after.entries()[0], expected, false);
    }
}
#[test]
fn only_projects_with_an_entry_to_look_up_are_read() {
    let names = ["p2", "p1", "p2", "wrong", "no-lock", "stale", "running"];
    let ids = ["901", "902", "903", "904", "905", "906", "907"];
    let mut fakes: Vec<_> = ["p2", "p1", "wrong", "no-lock", "stale", "running"]
        .iter()
        .map(|n| Fakes::new(n))
        .collect();
    for (f, project_ids, result, has_lock) in [(&mut fakes[0], vec!["901", "903"], Refused, true)] {
        for i in &project_ids {
            f.item(i, Areas::whole());
        }
        f.rows(
            project_ids
                .iter()
                .flat_map(|i| work(i, Fix, result, has_lock.then_some(LOCK_PATH)))
                .collect(),
        );
    }
    for (idx, id, result, lock) in [
        (1, "902", Failed, true),
        (2, "904", WrongTest, true),
        (3, "905", Refused, false),
    ] {
        fakes[idx].item(id, Areas::whole());
        fakes[idx].rows(work(id, Green, result, lock.then_some(LOCK_PATH)));
    }
    // A running entry is absent unless it has merge-wait evidence, and even then it must not be looked up.
    fakes[5].item("907", Areas::whole());
    fakes[5].list("main", &["907"]);
    fakes[5].rows(vec![s("907", Green, 1, 0)]);
    fakes[5]
        .locks
        .answers
        .insert("907".into(), Ok(Some(lock("907", Areas::whole(), true))));
    fakes[4].item("906", Areas::whole());
    let entries: Vec<_> = names.iter().zip(ids).map(|(n, i)| now(n, i)).collect();
    let projects: Vec<_> = fakes.iter().map(Fakes::project).collect();
    let spec = spec(&entries, &projects, 9);
    struct Stale;
    impl BaseRead for Stale {
        fn base_state(&self, _: &str) -> Result<BaseState, ToolError> {
            Ok(BaseState::Behind(1))
        }
    }
    let gathered: Vec<_> = fakes
        .iter()
        .map(|f| {
            if f.name == "stale" {
                gather_project(&f.project(), &["906"], &f.ports().with_base_read(&Stale))
            } else {
                f.gather(&ids)
            }
        })
        .collect();
    let status = view(&spec, &gathered);
    let before = pending_view(&spec, &status, &Evidence, Path::new(PROGRAM));
    assert!(before.entries().iter().any(|e| e.reason() == "wrong_test"));
    assert!(before.entries().iter().any(|e| e.reason() == "stale_base"));
    assert!(before.entries().iter().any(|e| e.reason() == "merge_wait"));
    assert_eq!(before.merge_projects(&status), ["p2", "p1"]);
}
