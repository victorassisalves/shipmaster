//! Item 144: wait decision table, timing and end texts.
// Status fixture ports follow status_unlisted.rs; no status contract is changed.
#![allow(dead_code)]
include!("../../shipmaster-cli/tests/fixtures/me.rs");

use AttemptResult::{Interrupted, Ok as EndOk};
use Phase::{Green, Red};
use shipmaster_core::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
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
    step: Option<RunStep>,
    log: Log,
    answers: BTreeMap<String, Result<Option<ItemLockState>, ToolError>>,
}
impl ItemLocks for Locks {
    fn step(&self, _: &str, _: &str, _: &ItemHolder) -> Option<RunStep> {
        self.step
    }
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
                step: None,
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

fn merge(id: &str) -> MergeRow {
    let sha = Sha::parse("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").unwrap();
    MergeRow::new(id, t(0), 7, sha, sha, &format!("item/{id}-w"), None)
}
fn closed(id: &str) -> ClosedRow {
    ClosedRow::new(id, t(0), ClosedSource::Pr, "7").unwrap()
}

fn request() -> WaitRequest<'static> {
    WaitRequest {
        project: "p1",
        item: "901",
        typed_file: true,
        after_merge: false,
        minutes: 60,
    }
}
fn ordinary() -> Fakes {
    let mut f = Fakes::new("p1");
    f.item("901", a(&["a"]));
    f
}
fn made(f: &Fakes, list: Option<QueueList>) -> StatusView {
    let entries: Vec<_> = list
        .into_iter()
        .map(|l| QueueEntry::new("p1", "901", l))
        .collect();
    let q = spec(&entries, &[f.project()], 8);
    status_view(&q, &[f.gather(&["901"])], &[], &[])
}
fn running(step: Option<RunStep>, listed: bool) -> StatusView {
    let mut f = ordinary();
    f.locks.step = step;
    f.locks
        .answers
        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
    made(&f, listed.then_some(QueueList::Now))
}
fn done(listed: bool) -> StatusView {
    let mut f = ordinary();
    f.journal.answer = Ok(Some(
        JournalRead::new("/j", vec![], vec![]).with_merges(vec![(0, merge("901"))]),
    ));
    made(&f, listed.then_some(QueueList::Now))
}
fn person(result: AttemptResult, listed: bool) -> StatusView {
    let mut f = ordinary();
    f.list("main", &["901"]);
    f.rows(vec![s("901", Green, 1, 0), e("901", Green, 1, 1, result)]);
    made(&f, listed.then_some(QueueList::Now))
}
fn unread(listed: bool) -> StatusView {
    let mut f = ordinary();
    f.git.root = Err(fail("git root", "broken"));
    made(&f, listed.then_some(QueueList::Now))
}
fn absent() -> StatusView {
    made(&ordinary(), None)
}
fn ready() -> StatusView {
    made(&ordinary(), Some(QueueList::Now))
}
fn entry(v: &StatusView) -> &StatusEntry {
    v.entries()
        .iter()
        .find(|e| e.entry().project() == "p1" && e.entry().item() == "901")
        .unwrap()
}
fn text_status(v: &StatusView) -> String {
    entry(v).text().into()
}
fn good(v: &StatusView, queue_runs: bool) -> Result<WaitRead, Refusal> {
    Ok(WaitRead {
        view: v.clone(),
        queue_runs,
    })
}
fn bad(n: usize) -> Refusal {
    Refusal::new(
        "shipmaster",
        &format!("read {n} failed"),
        "broken file",
        "repair it",
    )
}
struct Time {
    millis: Cell<i64>,
    jumps: RefCell<VecDeque<i64>>,
    sleeps: Cell<usize>,
}
impl Time {
    fn new(jumps: &[i64]) -> Self {
        Self {
            millis: Cell::new(T0),
            jumps: RefCell::new(jumps.iter().copied().collect()),
            sleeps: Cell::new(0),
        }
    }
}
impl WallClock for Time {
    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(self.millis.get().try_into().unwrap())
    }
}
impl Clock for Time {
    fn sleep(&self, duration: Duration) {
        assert_eq!(duration, Duration::from_secs(5));
        self.sleeps.set(self.sleeps.get() + 1);
        let movement = self.jumps.borrow_mut().pop_front().unwrap_or(5000);
        self.millis.set(self.millis.get() + movement);
    }
}
struct Observed {
    result: Result<Waited, Refusal>,
    reads: usize,
    sleeps: usize,
    prs: usize,
}
fn exercise(
    req: &WaitRequest<'_>,
    reads: Vec<Result<WaitRead, Refusal>>,
    number: Option<u64>,
    jumps: &[i64],
    slow: i64,
) -> Observed {
    let time = Time::new(jumps);
    let mut reads: VecDeque<_> = reads.into();
    let count = Cell::new(0);
    let prs = Cell::new(0);
    let result = wait_loop(
        req,
        &mut || {
            count.set(count.get() + 1);
            assert!(count.get() <= 200, "wait did not terminate");
            time.millis.set(time.millis.get() + slow);
            reads
                .pop_front()
                .expect("wait read beyond the expected end")
        },
        &|view| {
            prs.set(prs.get() + 1);
            assert!(view.projects().iter().any(|p| p.name() == "p1"));
            number
        },
        &time,
        &time,
    );
    Observed {
        result,
        reads: count.get(),
        sleeps: time.sleeps.get(),
        prs: prs.get(),
    }
}
fn ended(o: Observed, end: WaitEnd, code: u8, reads: usize, text: &str) {
    let got = o.result.unwrap();
    assert_eq!(got.end, end, "{}", got.text);
    assert_eq!(got.text, text);
    assert_eq!(got.end.exit_code(), code);
    assert_eq!(o.reads, reads);
    assert_eq!(o.sleeps, reads - 1);
    assert_eq!(o.prs, usize::from(end == WaitEnd::ReadyToMerge));
    assert_eq!(got.text.lines().count(), 2);
    assert!(!got.text.ends_with('\n'));
    assert!(!got.text.chars().any(|c| c.is_control() && c != '\n'));
}
fn end_done(o: Observed, reads: usize) {
    ended(
        o,
        WaitEnd::Done,
        0,
        reads,
        "p1 901: done\nNext: nothing; this item is finished",
    );
}
fn twice(v: &StatusView, queue: bool) -> Observed {
    exercise(
        &request(),
        vec![good(v, queue), good(v, queue)],
        None,
        &[],
        0,
    )
}
fn needs(v: &StatusView, listed: bool) -> String {
    format!(
        "p1 901: needs a person: {}\nNext: {}",
        text_status(v),
        if listed {
            "shipmaster pending /q/q.toml shows the evidence and what to do"
        } else {
            "read the output of its shipmaster run, or add \"p1 901\" to now in /q/q.toml and run shipmaster pending /q/q.toml"
        }
    )
}
const READ_LOGS: &str = "read /q/q.toml.orq/queue.log and /q/q.toml.orq/logs/p1-901.log, if they exist, for why it did not start, and fix that; then run shipmaster start /q/q.toml";
const READ_PROGRESS: &str = "shipmaster status /q/q.toml shows what is in progress; if that can start, run shipmaster start /q/q.toml (/q/q.toml.orq/queue.log says why when it does not); if not, finish or clear it first";
const SLOW_QUEUE: &str = "read /q/q.toml.orq/queue.log and /q/q.toml.orq/logs/p1-901.log, if they exist, for why it did not start; if they give no reason, the queue may still be fetching, so run the same command again; if they do, fix that and run shipmaster start /q/q.toml when this queue has ended, since a queue starts an item only once";
fn stopped(v: &StatusView, cause: &str, next: &str) -> String {
    format!("p1 901: stopped: {}; {cause}\nNext: {next}", text_status(v))
}
fn unknown() -> Refusal {
    Refusal::new(
        "shipmaster",
        "nothing is known of item 901 of project p1",
        "/q/q.toml does not name it, the project's journal has no row of it, and no run holds its lock",
        "check the id, or put \"p1 901\" in now in /q/q.toml and run shipmaster start /q/q.toml",
    )
}

#[test]
fn the_merge_wait_ends_at_the_first_read() {
    for listed in [true, false] {
        for list in [QueueList::Now, QueueList::Later] {
            for branches in [vec![], vec!["item/901-a"], vec!["item/901-a", "item/901-b"]] {
                for number in [Some(13), None] {
                    let mut f = ordinary();
                    f.locks.step = Some(RunStep::MergeWait);
                    f.locks
                        .answers
                        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
                    f.branches(&branches);
                    let v = made(&f, listed.then_some(list));
                    for typed_file in [true, false] {
                        for minutes in [60, 4] {
                            let req = WaitRequest {
                                typed_file,
                                minutes,
                                ..request()
                            };
                            let (what, how) = match (number, branches.as_slice()) {
                                (Some(n), _) => {
                                    (format!("PR #{n}"), format!("shipcraft merge {n}"))
                                }
                                (None, [branch]) => (
                                    format!("the PR of branch {branch}"),
                                    format!("gh pr view {branch} gives its number"),
                                ),
                                _ => ("its PR".into(), "shipcraft merge with its number".into()),
                            };
                            let again = format!(
                                "shipmaster wait{} p1 901 --after-merge{}",
                                if typed_file { " /q/q.toml" } else { "" },
                                if minutes == 60 { "" } else { " --timeout=4" }
                            );
                            ended(
                                exercise(&req, vec![good(&v, true)], number, &[], 0),
                                WaitEnd::ReadyToMerge,
                                10,
                                1,
                                &format!(
                                    "p1 901: ready to merge: {what}\nNext: check it and merge it (in /w/p1: {how}), then run {again}"
                                ),
                            );
                        }
                    }
                }
            }
        }
    }
    let mut f = ordinary();
    f.git.root = Err(fail("git root", "broken"));
    f.locks.step = Some(RunStep::MergeWait);
    f.locks
        .answers
        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
    let v = made(&f, None);
    assert!(v.projects()[0].problem().is_some());
    ended(
        exercise(&request(), vec![good(&v, true)], Some(13), &[], 0),
        WaitEnd::ReadyToMerge,
        10,
        1,
        "p1 901: ready to merge: PR #13\nNext: check it and merge it (in /w/p1: shipcraft merge 13), then run shipmaster wait /q/q.toml p1 901 --after-merge",
    );
    let f = ordinary();
    let q = QueueSpec::new(
        Path::new("/q/a\u{7}b.toml"),
        &[now("p1", "901")],
        &[f.project()],
        QueueLimits::new(8, 2, 1),
        &[],
    );
    let v = status_view(
        &q,
        person(AttemptResult::Refused, true).projects(),
        &[],
        &[],
    );
    ended(
        twice(&v, false),
        WaitEnd::NeedsPerson,
        11,
        2,
        "p1 901: needs a person: waits for a person: green ended refused\nNext: shipmaster pending '/q/ab.toml' shows the evidence and what to do",
    );
    // A view's file and repository paths, not the caller's relative path, make commands.
    let mut f = ordinary();
    f.git.root = Ok(PathBuf::from("/w/p one's"));
    f.locks.step = Some(RunStep::MergeWait);
    f.locks
        .answers
        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
    let project = f.project().with_path(Path::new("/w/p one's"));
    let q = QueueSpec::new(
        Path::new("/q/a b.toml"),
        &[now("p1", "901")],
        std::slice::from_ref(&project),
        QueueLimits::new(8, 2, 1),
        &[],
    );
    let v = status_view(
        &q,
        &[gather_project(&project, &["901"], &f.ports())],
        &[],
        &[],
    );
    ended(
        exercise(&request(), vec![good(&v, true)], Some(13), &[], 0),
        WaitEnd::ReadyToMerge,
        10,
        1,
        "p1 901: ready to merge: PR #13\nNext: check it and merge it (in '/w/p one'\\''s': shipcraft merge 13), then run shipmaster wait '/q/a b.toml' p1 901 --after-merge",
    );
}

#[test]
fn a_run_that_goes_on_is_followed() {
    let mut states = Vec::new();
    for listed in [true, false] {
        for step in [
            None,
            Some(RunStep::Red),
            Some(RunStep::Draft),
            Some(RunStep::Green),
            Some(RunStep::Fix),
            Some(RunStep::Pr),
            Some(RunStep::MergeWait),
        ] {
            states.push(running(step, listed));
        }
        for mode in ["run", "run_error", "item_error"] {
            let mut f = ordinary();
            match mode {
                "run" => {
                    f.runs
                        .answers
                        .insert("/w/p1/.git".into(), Ok(Some(rh("/w/p1/.git", 12, "901"))));
                }
                "run_error" => {
                    f.list("main", &["901"]);
                    f.runs
                        .answers
                        .insert(g("901"), Err(fail("probe", "unreadable")));
                }
                _ => {
                    f.locks
                        .answers
                        .insert("901".into(), Err(fail("probe", "unreadable")));
                }
            }
            states.push(made(&f, listed.then_some(QueueList::Now)));
        }
    }
    for v in states {
        let req = WaitRequest {
            after_merge: true,
            ..request()
        };
        let mut reads = (0..3).map(|_| good(&v, false)).collect::<Vec<_>>();
        reads.push(good(&done(true), false));
        end_done(exercise(&req, reads, None, &[], 0), 4);
    }
}

#[test]
fn a_done_item_ends_at_once() {
    for listed in [true, false] {
        // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
        for source in ["merge", "closed"] {
            let mut f = ordinary();
            f.journal.answer = Ok(Some(match source {
                "merge" => {
                    JournalRead::new("/j", vec![], vec![]).with_merges(vec![(0, merge("901"))])
                }
                _ => JournalRead::new("/j", vec![], vec![]).with_closures(vec![(0, closed("901"))]),
            }));
            let v = made(&f, listed.then_some(QueueList::Now));
            assert_eq!(entry(&v).word(), "done");
            let expected = format!(
                "p1 901: {}\nNext: nothing; this item is finished",
                text_status(&v)
            );
            ended(
                exercise(&request(), vec![good(&v, false)], None, &[], 0),
                WaitEnd::Done,
                0,
                1,
                &expected,
            );
        }
    }
}

#[test]
fn each_reason_that_needs_a_person_ends_at_the_second_read() {
    for listed in [true, false] {
        for reason in [
            "refused",
            "failed",
            "wrong_test",
            "ok_end",
            "two_interrupts",
            "no_rows",
            "branch_exists",
            "old_layout",
        ] {
            for hold in [false, true] {
                let mut f = ordinary();
                f.list("main", &["901"]);
                let rows = match reason {
                    "refused" => vec![
                        s("901", Green, 1, 0),
                        e("901", Green, 1, 1, AttemptResult::Refused),
                    ],
                    "failed" => vec![
                        s("901", Green, 1, 0),
                        e("901", Green, 1, 1, AttemptResult::Failed),
                    ],
                    "wrong_test" => vec![
                        s("901", Green, 1, 0),
                        e("901", Green, 1, 1, AttemptResult::WrongTest),
                    ],
                    "ok_end" => vec![s("901", Green, 1, 0), e("901", Green, 1, 1, EndOk)],
                    "two_interrupts" => vec![
                        s("901", Green, 1, 0),
                        e("901", Green, 1, 1, Interrupted),
                        s("901", Green, 2, 2),
                        e("901", Green, 2, 3, Interrupted),
                    ],
                    "no_rows" => vec![],
                    "branch_exists" => {
                        f.list("main", &[]);
                        f.branches(&["item/901-w"]);
                        vec![s("901", Red, 1, 0)]
                    }
                    _ => {
                        f.list("item/901-w", &[]);
                        vec![s("901", Red, 1, 0)]
                    }
                };
                f.rows(rows);
                if reason == "no_rows" && !listed {
                    f.journal.answer = Ok(Some(
                        JournalRead::new("/j", vec![], vec![])
                            .with_closures(vec![(0, closed("901"))]),
                    ));
                }
                let entries: Vec<_> = listed.then(|| now("p1", "901")).into_iter().collect();
                let q = spec(&entries, &[f.project()], 8);
                let last = if reason == "no_rows" {
                    None
                } else if reason == "two_interrupts" {
                    Some(t(3))
                } else if matches!(reason, "old_layout" | "branch_exists") {
                    Some(t(0))
                } else {
                    Some(t(1))
                };
                let answers = if hold {
                    vec![PendingAnswer::new(
                        &format!("p1/901/{reason}"),
                        last,
                        PendingChoice::Hold,
                        t(1000),
                    )]
                } else {
                    vec![]
                };
                let v = status_view(
                    &q,
                    &[gather_project(
                        &f.project(),
                        &["901"],
                        &f.ports().with_answers(&answers),
                    )],
                    &[],
                    &[],
                );
                assert_eq!(entry(&v).word(), "waits_for_person", "{reason}");
                assert_eq!(entry(&v).reason(), Some(reason));
                ended(
                    twice(&v, true),
                    WaitEnd::NeedsPerson,
                    11,
                    2,
                    &needs(&v, listed),
                );
            }
        }
    }
}

struct Base(BaseState);
impl BaseRead for Base {
    fn base_state(&self, _: &str) -> Result<BaseState, ToolError> {
        Ok(self.0)
    }
}
#[test]
fn a_stale_base_or_an_unread_project_needs_a_person() {
    let f = ordinary();
    let q = spec(&[now("p1", "901")], &[f.project()], 8);
    let stale = status_view(
        &q,
        &[gather_project(
            &f.project(),
            &["901"],
            &f.ports().with_base_read(&Base(BaseState::Behind(1))),
        )],
        &[],
        &[],
    );
    assert_eq!(entry(&stale).reason(), Some("stale_base"));
    for v in [stale, unread(true)] {
        for queue in [true, false] {
            ended(
                twice(&v, queue),
                WaitEnd::NeedsPerson,
                11,
                2,
                &needs(&v, true),
            );
        }
    }
}

// A prior fresh entry or an unlisted checkout can hold each kind of capacity.
fn capacity(reason: &str, unlisted: bool) -> StatusView {
    let mut f = ordinary();
    f.item(
        "900",
        a(&[if reason == "area_held" { "a" } else { "other" }]),
    );
    let mut other = Fakes::new("p2");
    other.item("900", a(&["other"]));
    if unlisted {
        if reason == "overall_limit" {
            other.git.list.as_mut().unwrap().push(
                WorktreeEntry::new(Path::new("/w/p2.orq/item-900")).with_branch("item/900-w"),
            );
            other.rows(vec![s("900", Red, 1, 1000)]);
        } else {
            f.list("main", &["900"]);
            f.rows(vec![s("900", Red, 1, 1000)]);
            f.locks.answers.insert(
                "900".into(),
                Ok(Some(lock(
                    "900",
                    a(&[if reason == "area_held" { "a" } else { "other" }]),
                    false,
                ))),
            );
        }
    }
    let holder = if reason == "overall_limit" {
        "p2"
    } else {
        "p1"
    };
    let mut entries = vec![now(holder, "900"), now("p1", "901")];
    if unlisted {
        entries.remove(0);
    }
    let project = QueueProject::new("p1", if reason == "project_limit" { 1 } else { 8 })
        .with_path(Path::new("/w/p1"));
    let q = spec(
        &entries,
        &[project.clone(), other.project()],
        if reason == "overall_limit" { 1 } else { 8 },
    );
    let v = status_view(
        &q,
        &[
            gather_project(&project, &["900", "901"], &f.ports()),
            other.gather(&["900"]),
        ],
        &[],
        &[],
    );
    assert_eq!(entry(&v).reason(), Some(reason));
    v
}
#[test]
fn with_no_queue_an_item_that_could_start_is_stopped() {
    let mut starts = vec![ready()];
    let f = ordinary();
    let q = spec(&[now("p1", "901")], &[f.project()], 8);
    starts.push(status_view(
        &q,
        &[gather_project(
            &f.project(),
            &["901"],
            &f.ports().with_base_read(&Base(BaseState::NotFetched)),
        )],
        &[],
        &[],
    ));
    let mut f = ordinary();
    f.list("main", &["901"]);
    f.rows(vec![s("901", Red, 1, 0)]);
    starts.push(made(&f, Some(QueueList::Now)));
    f.rows(vec![
        s("901", Red, 1, 0),
        e("901", Red, 1, 1, AttemptResult::Refused),
    ]);
    let q = spec(&[now("p1", "901")], &[f.project()], 8);
    let answers = [PendingAnswer::new(
        "p1/901/refused/red-1",
        Some(t(1)),
        PendingChoice::Retry,
        t(1000),
    )];
    starts.push(status_view(
        &q,
        &[gather_project(
            &f.project(),
            &["901"],
            &f.ports().with_answers(&answers),
        )],
        &[],
        &[],
    ));
    for v in starts {
        assert_eq!(entry(&v).word(), "can_start");
        ended(
            twice(&v, false),
            WaitEnd::Stopped,
            12,
            2,
            &stopped(&v, "no queue runs on /q/q.toml", READ_LOGS),
        );
    }
    for reason in ["area_held", "project_limit", "overall_limit"] {
        for unlisted in [false, true] {
            let v = capacity(reason, unlisted);
            ended(
                twice(&v, false),
                WaitEnd::Stopped,
                12,
                2,
                &stopped(&v, "no queue runs on /q/q.toml", READ_PROGRESS),
            );
        }
    }
}

#[test]
fn with_a_queue_a_full_queue_is_waited_for() {
    for reason in ["area_held", "project_limit", "overall_limit"] {
        let v = capacity(reason, false);
        let req = WaitRequest {
            minutes: 1,
            ..request()
        };
        ended(
            exercise(
                &req,
                (0..13).map(|_| good(&v, true)).collect(),
                None,
                &[],
                0,
            ),
            WaitEnd::StillGoing,
            20,
            13,
            &format!(
                "p1 901: still {}, after 1 min\nNext: run the same command again",
                text_status(&v)
            ),
        );
        let mut reads = (0..3).map(|_| good(&v, true)).collect::<Vec<_>>();
        reads.extend([good(&v, false), good(&v, false)]);
        ended(
            exercise(&req, reads, None, &[], 0),
            WaitEnd::Stopped,
            12,
            5,
            &stopped(&v, "no queue runs on /q/q.toml", READ_PROGRESS),
        );
    }
}
#[test]
fn a_queue_gets_120_seconds_to_start_an_item() {
    let v = ready();
    for interruption in [
        None,
        Some(good(&capacity("area_held", false), true)),
        Some(Err(bad(1))),
    ] {
        let mut reads = (0..24).map(|_| good(&v, true)).collect::<Vec<_>>();
        let expected = if let Some(interruption) = interruption {
            reads.push(interruption);
            reads.extend((0..25).map(|_| good(&v, true)));
            50
        } else {
            reads.push(good(&v, true));
            25
        };
        ended(
            exercise(&request(), reads, None, &[], 0),
            WaitEnd::Stopped,
            12,
            expected,
            &stopped(&v, "the queue has not started it in 120 s", SLOW_QUEUE),
        );
    }
}
#[test]
fn any_other_wait_is_stopped() {
    let mut cases = Vec::new();
    for list in [QueueList::Next, QueueList::Later] {
        cases.push(made(&ordinary(), Some(list)));
    }
    let mut f = ordinary();
    f.list("main", &["901"]);
    f.rows(vec![s("901", Red, 1, 0)]);
    cases.push(made(&f, None));
    f.rows(vec![
        s("901", Red, 1, 0),
        e("901", Red, 1, 1, AttemptResult::Refused),
    ]);
    let answers = [PendingAnswer::new(
        "p1/901/refused/red-1",
        Some(t(1)),
        PendingChoice::Retry,
        t(1000),
    )];
    for list in [None, Some(QueueList::Next), Some(QueueList::Later)] {
        let entries: Vec<_> = list
            .into_iter()
            .map(|l| QueueEntry::new("p1", "901", l))
            .collect();
        let q = spec(&entries, &[f.project()], 8);
        cases.push(status_view(
            &q,
            &[gather_project(
                &f.project(),
                &["901"],
                &f.ports().with_answers(&answers),
            )],
            &[],
            &[],
        ));
    }
    let mut p2 = Fakes::new("p2");
    p2.git.root = Err(fail("git root", "broken"));
    let q = spec(&[now("p1", "901")], &[f.project(), p2.project()], 8);
    cases.push(status_view(
        &q,
        &[ordinary().gather(&["901"]), p2.gather(&[])],
        &[],
        &[],
    ));
    cases.push(status_view_locks_unlisted(
        &q,
        &[ordinary().gather(&["901"])],
        &[],
        &[],
        &fail("list", "broken"),
    ));
    let q = spec(&[now("p1", "901")], &[f.project()], 8);
    cases.push(status_view(&q, &[], &[], &[]));
    let gated = f.project().with_card_gate();
    let q = spec(&[now("p1", "901")], std::slice::from_ref(&gated), 8);
    cases.push(status_view(
        &q,
        &[gather_project(&gated, &["901"], &ordinary().ports())],
        &[],
        &[],
    ));
    for v in cases {
        for queue in [false, true] {
            assert_eq!(entry(&v).word(), "waits");
            let next = if matches!(entry(&v).reason(), Some("not_in_now" | "not_listed")) {
                "put \"p1 901\" in now in /q/q.toml, then run shipmaster start /q/q.toml"
            } else {
                "fix what the line above says, then run shipmaster start /q/q.toml, which says so when a queue already runs"
            };
            ended(
                twice(&v, queue),
                WaitEnd::Stopped,
                12,
                2,
                &stopped(
                    &v,
                    if queue {
                        "the queue does not start it while this holds"
                    } else {
                        "no queue runs on /q/q.toml"
                    },
                    next,
                ),
            );
        }
    }
}
#[test]
fn an_item_with_no_entry() {
    let v = unread(false);
    assert!(v.entries().is_empty());
    ended(
        twice(&v, true),
        WaitEnd::NeedsPerson,
        11,
        2,
        "p1 901: needs a person: project p1 cannot be read: git root failed: broken\nNext: shipmaster pending /q/q.toml shows the evidence and what to do",
    );
    let mut f = ordinary();
    f.list("main", &["901"]);
    for v in [absent(), made(&f, None)] {
        let got = twice(&v, false);
        assert_eq!(got.result, Err(unknown()));
        assert_eq!(got.reads, 2);
        assert_eq!(got.prs, 0);
    }
}
#[test]
fn one_odd_read_ends_nothing() {
    let run = running(Some(RunStep::Green), true);
    let mut odd = vec![
        person(AttemptResult::Refused, true),
        unread(true),
        ready(),
        made(&ordinary(), Some(QueueList::Later)),
        unread(false),
        absent(),
    ];
    for v in odd.drain(..) {
        end_done(
            exercise(
                &request(),
                vec![
                    good(&run, false),
                    good(&v, false),
                    good(&run, false),
                    good(&done(true), false),
                ],
                None,
                &[],
                0,
            ),
            4,
        );
    }
    let p = person(AttemptResult::Refused, true);
    end_done(
        exercise(
            &request(),
            vec![
                good(&p, false),
                good(&ready(), false),
                good(&done(true), false),
            ],
            None,
            &[],
            0,
        ),
        3,
    );
    end_done(
        exercise(
            &request(),
            vec![
                good(&p, false),
                Err(bad(1)),
                good(&p, false),
                good(&done(true), false),
            ],
            None,
            &[],
            0,
        ),
        4,
    );
    // A row's confirmation uses its later text, even when its person reason changes.
    let failed = person(AttemptResult::Failed, true);
    ended(
        exercise(
            &request(),
            vec![good(&p, false), good(&failed, false)],
            None,
            &[],
            0,
        ),
        WaitEnd::NeedsPerson,
        11,
        2,
        &needs(&failed, true),
    );
}
#[test]
fn the_limit_ends_with_exit_20() {
    let req = WaitRequest {
        minutes: 1,
        after_merge: true,
        ..request()
    };
    for listed in [true, false] {
        for step in [Some(RunStep::MergeWait), None] {
            let v = running(step, listed);
            let status = if listed {
                text_status(&v)
            } else {
                "running".into()
            };
            let suffix = if step.is_none() {
                "; its run has recorded no step, and without one shipmaster cannot see when it waits for your merge: read /q/q.toml.orq/logs/p1-901.log, or its own output when no queue started it"
            } else {
                ""
            };
            ended(
                exercise(
                    &req,
                    (0..13).map(|_| good(&v, false)).collect(),
                    None,
                    &[],
                    0,
                ),
                WaitEnd::StillGoing,
                20,
                13,
                &format!(
                    "p1 901: still {status}{}, after 1 min{suffix}\nNext: run the same command again",
                    if step.is_some() {
                        ", step merge_wait"
                    } else {
                        ""
                    }
                ),
            );
        }
        let mut f = ordinary();
        f.runs
            .answers
            .insert("/w/p1/.git".into(), Ok(Some(rh("/w/p1/.git", 12, "901"))));
        let v = made(&f, listed.then_some(QueueList::Now));
        ended(
            exercise(
                &req,
                (0..13).map(|_| good(&v, false)).collect(),
                None,
                &[],
                0,
            ),
            WaitEnd::StillGoing,
            20,
            13,
            &format!(
                "p1 901: still {}, after 1 min; its run has no --queue, so shipmaster cannot see when it waits for your merge\nNext: run the same command again",
                if listed {
                    text_status(&v)
                } else {
                    "running".into()
                }
            ),
        );
    }
    let mut f = ordinary();
    f.locks.step = Some(RunStep::Green);
    f.locks
        .answers
        .insert("901".into(), Ok(Some(lock("901", a(&["a"]), true))));
    f.runs
        .answers
        .insert("/w/p1/.git".into(), Ok(Some(rh("/w/p1/.git", 12, "901"))));
    let v = made(&f, Some(QueueList::Now));
    ended(
        exercise(
            &req,
            (0..13).map(|_| good(&v, true)).collect(),
            None,
            &[],
            0,
        ),
        WaitEnd::StillGoing,
        20,
        13,
        &format!(
            "p1 901: still {}, step green, after 1 min\nNext: run the same command again",
            text_status(&v)
        ),
    );
    let run = running(Some(RunStep::Green), true);
    for last in [good(&unread(false), false), good(&absent(), false)] {
        let mut reads = (0..12).map(|_| good(&run, false)).collect::<Vec<_>>();
        reads.push(last);
        ended(
            exercise(&req, reads, None, &[], 0),
            WaitEnd::StillGoing,
            20,
            13,
            "p1 901: still without an entry in shipmaster status, after 1 min\nNext: run the same command again",
        );
    }
    let mut reads = (0..12).map(|_| good(&run, false)).collect::<Vec<_>>();
    reads.extend([Err(bad(1)), good(&run, false)]);
    ended(
        exercise(&req, reads, None, &[], 0),
        WaitEnd::StillGoing,
        20,
        14,
        &format!(
            "p1 901: still {}, step green, after 1 min\nNext: run the same command again",
            text_status(&run)
        ),
    );
}
#[test]
fn a_night_asleep_counts_one_minute() {
    let run = running(Some(RunStep::Green), true);
    let req = WaitRequest {
        minutes: 2,
        ..request()
    };
    let reads = (0..14).map(|_| good(&run, true)).collect();
    ended(
        exercise(&req, reads, None, &[9 * 3600 * 1000], 0),
        WaitEnd::StillGoing,
        20,
        14,
        &format!(
            "p1 901: still {}, step green, after 2 min; the clock moved 539 min more, so this machine probably slept\nNext: run the same command again",
            text_status(&run)
        ),
    );
    for (jump, clause) in [
        (120_000, ""),
        (
            121_000,
            "; the clock moved 1 min more, so this machine probably slept",
        ),
    ] {
        let v = running(Some(RunStep::MergeWait), true);
        ended(
            exercise(
                &request(),
                vec![good(&run, true), good(&v, true)],
                Some(13),
                &[jump],
                0,
            ),
            WaitEnd::ReadyToMerge,
            10,
            2,
            &format!(
                "p1 901: ready to merge: PR #13{clause}\nNext: check it and merge it (in /w/p1: shipcraft merge 13), then run shipmaster wait /q/q.toml p1 901 --after-merge"
            ),
        );
    }
}
#[test]
fn a_slow_read_counts_and_a_clock_set_back_does_not_stop_time() {
    let run = running(Some(RunStep::Green), true);
    let req = WaitRequest {
        minutes: 1,
        ..request()
    };
    ended(
        exercise(
            &req,
            (0..4).map(|_| good(&run, true)).collect(),
            None,
            &[],
            20_000,
        ),
        WaitEnd::StillGoing,
        20,
        4,
        &format!(
            "p1 901: still {}, step green, after 1 min\nNext: run the same command again",
            text_status(&run)
        ),
    );
    ended(
        exercise(
            &req,
            (0..13).map(|_| good(&run, true)).collect(),
            None,
            &[-3_600_000],
            0,
        ),
        WaitEnd::StillGoing,
        20,
        13,
        &format!(
            "p1 901: still {}, step green, after 1 min\nNext: run the same command again",
            text_status(&run)
        ),
    );
}
#[test]
fn failed_reads() {
    let first = exercise(&request(), vec![Err(bad(0))], None, &[], 0);
    assert_eq!(first.result, Err(bad(0)));
    assert_eq!((first.reads, first.sleeps, first.prs), (1, 0, 0));
    let run = running(Some(RunStep::Green), true);
    let mut reads = vec![good(&run, true)];
    reads.extend((1..=11).map(|n| Err(bad(n))));
    reads.push(good(&run, true));
    reads.extend((12..=22).map(|n| Err(bad(n))));
    reads.push(good(&done(true), false));
    end_done(exercise(&request(), reads, None, &[], 0), 25);
    let mut reads = vec![good(&run, true)];
    reads.extend((1..=12).map(|n| Err(bad(n))));
    let last = exercise(&request(), reads, None, &[], 0);
    assert_eq!(last.result, Err(bad(12)));
    assert_eq!((last.reads, last.sleeps, last.prs), (13, 12, 0));
    assert_eq!(WAIT_POLL, Duration::from_secs(5));
}
