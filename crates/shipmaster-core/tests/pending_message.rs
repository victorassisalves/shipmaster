//! Item 149: what became of the last message.
#![allow(dead_code)]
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

fn answer(row: Option<i64>, at: i64, note: bool) -> PendingAnswer {
    let answer = PendingAnswer::new(
        "p1/901/refused/green-1",
        row.map(t),
        PendingChoice::Retry,
        t(at),
    );
    if note {
        answer.with_note(PendingNote::new("read the CI log first").unwrap())
    } else {
        answer
    }
}
fn carried(n: u32, at: i64, a: &PendingAnswer) -> JournalRow {
    let JournalRow::Start(start) = s("901", Green, n, at) else {
        unreachable!()
    };
    JournalRow::Start(start.with_answer(AnswerRef::new(a.at(), a.choice(), a.note().is_some())))
}
fn base() -> Fakes {
    let mut f = Fakes::new("p1");
    f.item("901", Areas::whole());
    f.list("main", &["901"]);
    f.rows(vec![s("901", Green, 1, 0), e("901", Green, 1, 1, Refused)]);
    f
}
fn hold(f: &mut Fakes, held: bool, since: i64) {
    f.locks.answers.insert(
        "901".into(),
        Ok(Some(ItemLockState::new(
            held,
            Some(hl("901", Areas::whole(), since)),
        ))),
    );
}
fn status(f: &Fakes, answers: &[PendingAnswer], list: Option<QueueList>) -> StatusView {
    let entries: Vec<_> = list
        .map(|l| QueueEntry::new("p1", "901", l))
        .into_iter()
        .collect();
    let spec = spec(&entries, &[f.project()], 4);
    let project = gather_project(&f.project(), &["901"], &f.ports().with_answers(answers));
    view(&spec, &[project])
}
fn check(
    v: &StatusView,
    answers: &[PendingAnswer],
    a: &PendingAnswer,
    state: PendingMessageState,
    attempt: Option<(Phase, u32)>,
    result: Option<AttemptResult>,
) {
    let got = v
        .message("p1", "901", answers)
        .expect("the last retry is a message");
    assert_eq!(got.answer(), a);
    assert_eq!(
        (got.state(), got.attempt(), got.result()),
        (state, attempt, result)
    );
    let names = [
        (PendingMessageState::Queued, "queued"),
        (PendingMessageState::Working, "working"),
        (PendingMessageState::Done, "done"),
        (PendingMessageState::NotDelivered, "not_delivered"),
    ];
    for (state, name) in names {
        assert_eq!(state.name(), name);
    }
}
fn merged(f: &mut Fakes) {
    let j = f.journal.answer.as_mut().unwrap().as_mut().unwrap();
    *j = j.clone().with_merges(vec![(
        j.rows().len(),
        MergeRow::new(
            "901",
            t(9),
            10,
            Sha::parse(&"a".repeat(40)).unwrap(),
            Sha::parse(&"b".repeat(40)).unwrap(),
            "item/901-w",
            None,
        ),
    )]);
}
fn closed(f: &mut Fakes) {
    let j = f.journal.answer.as_mut().unwrap().as_mut().unwrap();
    *j = j.clone().with_closures(vec![(
        j.rows().len(),
        ClosedRow::new("901", t(9), ClosedSource::Pr, "42").unwrap(),
    )]);
}

#[test]
fn a_session_that_got_the_message_has_its_result() {
    for result in [EndOk, Refused, Failed, Interrupted, WrongTest] {
        for held in [false, true] {
            for finish in ["normal", "merged", "merged-no-worktree", "hold"] {
                let a = answer(Some(1), 2, true);
                let mut answers = vec![a.clone()];
                let mut f = base();
                let rows = vec![
                    carried(2, 3, &a),
                    e("901", Green, 2, 4, result),
                    s("901", Fix, 1, 5),
                ];
                f.rows(rows);
                hold(&mut f, held, 3);
                if finish.starts_with("merged") {
                    merged(&mut f);
                }
                if finish == "merged-no-worktree" {
                    f.list("main", &[]);
                }
                if finish == "hold" {
                    answers.push(PendingAnswer::new(
                        a.id(),
                        Some(t(1)),
                        PendingChoice::Hold,
                        t(6),
                    ));
                }
                check(
                    &status(&f, &answers, Some(QueueList::Now)),
                    &answers,
                    &a,
                    PendingMessageState::Done,
                    Some((Green, 2)),
                    Some(result),
                );
            }
        }
    }
}
#[test]
fn an_open_session_is_working_while_a_run_holds_the_item() {
    for mode in ["held", "no-holder", "unreadable", "free", "run-only"] {
        for other_end in [false, true] {
            let a = answer(Some(1), 2, false);
            let answers = [a.clone()];
            let mut f = base();
            let mut rows = vec![carried(2, 3, &a)];
            if other_end {
                rows.push(e("901", Green, 1, 4, EndOk));
            }
            f.rows(rows);
            match mode {
                "held" => hold(&mut f, true, 3),
                "no-holder" => {
                    f.locks
                        .answers
                        .insert("901".into(), Ok(Some(ItemLockState::new(true, None))));
                }
                "unreadable" => {
                    f.locks
                        .answers
                        .insert("901".into(), Err(fail("lock", "cannot open")));
                }
                "run-only" => {
                    f.runs
                        .answers
                        .insert(g("901"), Ok(Some(rh("/w/p1/.git", 42, "901"))));
                }
                _ => (),
            }
            let working = matches!(mode, "held" | "no-holder" | "unreadable");
            check(
                &status(&f, &answers, Some(QueueList::Now)),
                &answers,
                &a,
                if working {
                    PendingMessageState::Working
                } else {
                    PendingMessageState::Done
                },
                Some((Green, 2)),
                if working { None } else { Some(Interrupted) },
            );
        }
    }
}
#[test]
fn a_message_given_again_follows_the_later_session() {
    for held in [false, true] {
        for second in ["absent", "open", "ended"] {
            let a = answer(Some(1), 2, true);
            let answers = [a.clone()];
            let mut f = base();
            let mut rows = vec![carried(2, 3, &a), e("901", Green, 2, 4, Interrupted)];
            if second != "absent" {
                rows.push(carried(3, 5, &a));
            }
            if second == "ended" {
                rows.push(e("901", Green, 3, 6, EndOk));
            }
            f.rows(rows);
            hold(&mut f, held, 3);
            let working = second == "open" && held;
            check(
                &status(&f, &answers, Some(QueueList::Now)),
                &answers,
                &a,
                if working {
                    PendingMessageState::Working
                } else {
                    PendingMessageState::Done
                },
                Some((Green, if second == "absent" { 2 } else { 3 })),
                if working {
                    None
                } else {
                    Some(if second == "ended" {
                        EndOk
                    } else {
                        Interrupted
                    })
                },
            );
        }
    }
}
#[test]
fn a_message_no_run_has_taken_is_queued() {
    for note in [false, true] {
        for kind in [
            "failed", "no-row", "next", "unlisted", "branch", "merged", "closed",
        ] {
            for mode in ["no-lock", "old-lock", "run-only"] {
                let mut f = base();
                if kind == "failed" {
                    f.rows(vec![e("901", Green, 1, 1, Failed)]);
                }
                if kind == "no-row" {
                    f.rows(vec![]);
                }
                if kind == "branch" {
                    f.list("main", &[]);
                    f.branches(&["item/901-w"]);
                }
                if kind == "merged" {
                    merged(&mut f);
                }
                if kind == "closed" {
                    closed(&mut f);
                }
                let a = answer(if kind == "no-row" { None } else { Some(1) }, 10, note);
                let answers = [a.clone()];
                if mode == "old-lock" {
                    hold(&mut f, false, 9);
                }
                if mode == "run-only" && kind != "branch" {
                    f.runs
                        .answers
                        .insert(g("901"), Ok(Some(rh("/w/p1/.git", 42, "901"))));
                }
                let list = match kind {
                    "next" => Some(QueueList::Next),
                    "unlisted" => None,
                    _ => Some(QueueList::Now),
                };
                check(
                    &status(&f, &answers, list),
                    &answers,
                    &a,
                    PendingMessageState::Queued,
                    None,
                    None,
                );
            }
        }
    }
}
#[test]
fn a_message_a_run_can_still_give_is_queued() {
    for note in [false, true] {
        for mode in [
            "after",
            "before",
            "old-merge-wait",
            "no-holder",
            "unreadable",
            "interrupted",
            "two-open",
        ] {
            let mut f = base();
            let interrupted = matches!(mode, "interrupted" | "two-open");
            let a = answer(Some(if interrupted { 4 } else { 1 }), 5, note);
            let answers = [a.clone()];
            hold(
                &mut f,
                true,
                if matches!(mode, "before" | "old-merge-wait") {
                    3
                } else {
                    6
                },
            );
            if mode == "old-merge-wait" {
                f.locks.step = Some(RunStep::MergeWait);
            }
            if mode == "no-holder" {
                f.locks
                    .answers
                    .insert("901".into(), Ok(Some(ItemLockState::new(true, None))));
            }
            if mode == "unreadable" {
                f.locks
                    .answers
                    .insert("901".into(), Err(fail("lock", "unreadable")));
            }
            if interrupted {
                let mut rows = vec![
                    s("901", Green, 1, 0),
                    e("901", Green, 1, 1, Interrupted),
                    s("901", Green, 2, 2),
                    e("901", Green, 2, 3, Interrupted),
                    s("901", Green, 3, 4),
                ];
                if mode == "two-open" {
                    rows.insert(0, s("901", Red, 1, -1));
                    rows.push(e("901", Red, 1, 6, Interrupted));
                }
                rows.push(e("901", Green, 3, 7, Interrupted));
                f.rows(rows);
            }
            check(
                &status(&f, &answers, Some(QueueList::Now)),
                &answers,
                &a,
                PendingMessageState::Queued,
                None,
                None,
            );
        }
    }
}
#[test]
fn the_merge_wait_tells_a_note_from_a_plain_retry() {
    for note in [false, true] {
        for since in [2, 3] {
            for step in [RunStep::MergeWait, RunStep::Pr] {
                let a = answer(Some(1), 2, note);
                let answers = [a.clone()];
                let mut f = base();
                hold(&mut f, true, since);
                f.locks.step = Some(step);
                let expected = if step != RunStep::MergeWait {
                    PendingMessageState::Queued
                } else if note {
                    PendingMessageState::NotDelivered
                } else {
                    PendingMessageState::Done
                };
                check(
                    &status(&f, &answers, Some(QueueList::Now)),
                    &answers,
                    &a,
                    expected,
                    None,
                    None,
                );
            }
        }
    }
}
#[test]
fn a_finished_item_never_shows_queued() {
    for note in [false, true] {
        // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
        for kind in ["merged", "merged-worktree", "closed"] {
            for spent in [false, true] {
                if kind == "merged-worktree" && !spent {
                    continue;
                }
                let mut f = base();
                if kind != "merged-worktree" {
                    f.list("main", &[]);
                }
                if kind.starts_with("merged") {
                    merged(&mut f);
                }
                if kind == "closed" {
                    closed(&mut f);
                }
                let a = answer(Some(1), 10, note);
                let answers = [a.clone()];
                hold(&mut f, false, if spent { 11 } else { 9 });
                let expected = if kind.starts_with("merged") && !note {
                    PendingMessageState::Done
                } else {
                    PendingMessageState::NotDelivered
                };
                check(
                    &status(&f, &answers, Some(QueueList::Now)),
                    &answers,
                    &a,
                    expected,
                    None,
                    None,
                );
            }
        }
    }
}
#[test]
fn a_message_no_session_can_get_is_not_delivered() {
    for note in [false, true] {
        for kind in [
            "spent",
            "closed-open",
            "two-open",
            "start",
            "other-answer",
            "ok",
            "no-row",
            "hold",
            "hold-interrupted",
            "missing-row",
        ] {
            for held in [false, true] {
                if held && matches!(kind, "spent" | "closed-open" | "two-open") {
                    continue;
                }
                let mut f = base();
                let row = match kind {
                    "no-row" => None,
                    "missing-row" => Some(-10),
                    "closed-open" | "two-open" | "hold-interrupted" => Some(4),
                    _ => Some(1),
                };
                let a = answer(row, 5, note);
                let mut answers = vec![a.clone()];
                let mut rows = vec![s("901", Green, 1, 0), e("901", Green, 1, 1, Refused)];
                match kind {
                    "closed-open" | "two-open" | "hold-interrupted" => {
                        rows = vec![
                            s("901", Green, 1, 0),
                            e("901", Green, 1, 1, Interrupted),
                            s("901", Green, 2, 2),
                            e("901", Green, 2, 3, Interrupted),
                            s("901", Green, 3, 4),
                        ];
                        if kind == "two-open" {
                            rows.insert(0, s("901", Red, 1, -1));
                            rows.push(e("901", Red, 1, 6, Interrupted));
                        }
                        rows.push(e("901", Green, 3, 7, Interrupted));
                        if kind == "hold-interrupted" {
                            answers.push(PendingAnswer::new(
                                a.id(),
                                Some(t(7)),
                                PendingChoice::Hold,
                                t(8),
                            ));
                        }
                    }
                    "start" | "no-row" => rows.push(s("901", Green, 2, 6)),
                    "other-answer" => {
                        rows.push(carried(2, 6, &answer(Some(1), 3, note)));
                        rows.push(e("901", Green, 2, 7, Refused));
                    }
                    "ok" => rows.push(e("901", Green, 1, 6, EndOk)),
                    "hold" => answers.push(PendingAnswer::new(
                        a.id(),
                        Some(t(1)),
                        PendingChoice::Hold,
                        t(6),
                    )),
                    _ => (),
                }
                f.rows(rows);
                hold(&mut f, held, 6);
                check(
                    &status(&f, &answers, Some(QueueList::Now)),
                    &answers,
                    &a,
                    PendingMessageState::NotDelivered,
                    None,
                    None,
                );
            }
        }
    }
}
#[test]
fn the_last_message_of_the_item_counts() {
    for same_row in [false, true] {
        let first = answer(Some(1), 2, true);
        let last = answer(Some(if same_row { 1 } else { 4 }), 5, false);
        let mut f = base();
        f.rows(vec![carried(2, 3, &first), e("901", Green, 2, 4, Refused)]);
        let hold = PendingAnswer::new(first.id(), last.at_row(), PendingChoice::Hold, t(6));
        // File order is authoritative even if timestamps are not monotonic.
        let earlier_at = answer(
            last.at_row().map(|_| if same_row { 1 } else { 4 }),
            1,
            false,
        );
        for answers in [
            vec![first.clone(), last.clone()],
            vec![first.clone(), last.clone(), hold.clone()],
            vec![last.clone(), earlier_at.clone()],
        ] {
            let expected = answers
                .iter()
                .rev()
                .find(|a| a.choice() != PendingChoice::Hold)
                .unwrap();
            let v = status(&f, &answers, Some(QueueList::Now));
            assert_eq!(v.message("p1", "901", &answers).unwrap().answer(), expected);
            assert!(v.entries().iter().all(|e| e.message().is_none()));
            let enriched = v.clone().with_messages(&answers);
            assert_eq!(v.to_string(), enriched.to_string());
            assert_eq!(v.projects(), enriched.projects());
            assert_eq!(v.file(), enriched.file());
            assert_eq!(v.limits(), enriched.limits());
            assert_eq!(v.in_progress(), enriched.in_progress());
            assert_eq!(
                v.slots(SlotKind::Session),
                enriched.slots(SlotKind::Session)
            );
            assert_eq!(v.slots(SlotKind::Runner), enriched.slots(SlotKind::Runner));
            assert_eq!(v.entries().len(), enriched.entries().len());
            for (before, after) in v.entries().iter().zip(enriched.entries()) {
                assert_eq!(
                    (before.answer(), before.listed(), before.list()),
                    (after.answer(), after.listed(), after.list())
                );
                assert_eq!(
                    after.message(),
                    v.message(before.entry().project(), before.entry().item(), &answers)
                        .as_ref()
                );
                assert_eq!(
                    (
                        before.entry(),
                        before.word(),
                        before.start(),
                        before.reason(),
                        before.phase(),
                        before.holder(),
                        before.area(),
                        before.text(),
                        before.closure()
                    ),
                    (
                        after.entry(),
                        after.word(),
                        after.start(),
                        after.reason(),
                        after.phase(),
                        after.holder(),
                        after.area(),
                        after.text(),
                        after.closure()
                    )
                );
            }
        }
        for answers in [
            vec![],
            vec![hold],
            vec![PendingAnswer::new(
                "p2/901/refused/green-1",
                Some(t(1)),
                PendingChoice::Retry,
                t(2),
            )],
        ] {
            assert!(
                status(&f, &answers, Some(QueueList::Now))
                    .message("p1", "901", &answers)
                    .is_none()
            );
        }
        assert!(
            status(&f, std::slice::from_ref(&last), Some(QueueList::Now))
                .message("p1", "999", std::slice::from_ref(&last))
                .is_none()
        );
        for held in [false, true] {
            hold_problem(&mut f, held);
            assert!(
                status(&f, std::slice::from_ref(&last), Some(QueueList::Now))
                    .message("p1", "901", std::slice::from_ref(&last))
                    .is_none()
            );
        }
    }
}
fn hold_problem(f: &mut Fakes, held: bool) {
    f.journal.answer = Err(fail("journal", "cannot read"));
    hold(f, held, 7);
}
