//! Item 163: planner precedence and project-lock lifetime through frozen ports.
use shipmaster_core::*;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
const FILE: &str = "/q/q.toml";
fn t() -> Timestamp {
    Timestamp::from_unix_millis(1796565787120)
}
fn other() -> OtherQueue {
    OtherQueue::new("/q/other.toml", Some(77))
}
fn wait_line() -> &'static str {
    "shipmaster queue: p1 901 waits: another shipmaster queue runs this project: /q/other.toml (pid 77)"
}
fn spec(names: &[&str]) -> QueueSpec {
    let projects: Vec<_> = names
        .iter()
        .map(|p| QueueProject::new(p, 4).with_path(&PathBuf::from(format!("/w/{p}"))))
        .collect();
    let entries: Vec<_> = names
        .iter()
        .map(|p| {
            QueueEntry::new(
                p,
                match *p {
                    "p1" => "901",
                    "p2" => "902",
                    _ => "903",
                },
                QueueList::Now,
            )
        })
        .collect();
    QueueSpec::new(
        Path::new(FILE),
        &entries,
        &projects,
        QueueLimits::new(8, 4, 4),
        &[],
    )
}
#[derive(Default)]
struct Trace {
    now: u64,
    calls: Vec<String>,
}
type Shared = Arc<Mutex<Trace>>;
struct Fixture {
    shared: Shared,
    initial: QueueSpec,
    changed: Option<QueueSpec>,
    other_until: u64,
    fail: bool,
    hold_until: u64,
    children_until: u64,
    spawned: RefCell<Vec<ChildRequest>>,
}
impl Fixture {
    fn new(names: &[&str]) -> Self {
        Self {
            shared: Arc::new(Mutex::new(Trace::default())),
            initial: spec(names),
            changed: None,
            other_until: 0,
            fail: false,
            hold_until: 0,
            children_until: 60000,
            spawned: RefCell::new(vec![]),
        }
    }
    fn now(&self) -> u64 {
        self.shared.lock().unwrap().now
    }
    fn note(&self, text: String) {
        self.shared.lock().unwrap().calls.push(text);
    }
    fn logs(&self) -> Vec<String> {
        self.shared.lock().unwrap().calls.clone()
    }
    fn run(&self, once: bool) -> (QueueEnd, Vec<String>) {
        let ports = QueuePorts::new(self, self, self, self, self, self, self)
            .with_project_locks(self)
            .with_wait_lines();
        let mut lines = vec![];
        let result = queue_loop(&self.initial, once, &ports, &mut |line| {
            lines.push(line.to_owned())
        })
        .unwrap();
        (result, lines)
    }
    fn takes(&self, p: &str) -> Vec<String> {
        self.logs()
            .into_iter()
            .filter(|l| l.starts_with(&format!("take {p} ")))
            .collect()
    }
}
impl Clock for Fixture {
    fn sleep(&self, d: Duration) {
        let mut s = self.shared.lock().unwrap();
        s.now += d.as_millis() as u64;
        assert!(s.now < 180000, "queue did not end");
    }
}
impl WallClock for Fixture {
    fn now(&self) -> Timestamp {
        t()
    }
}
impl QueueSource for Fixture {
    fn read(&self, file: &Path) -> Result<QueueSpec, QueueRefused> {
        assert_eq!(file, Path::new(FILE));
        self.note(format!("read {}", self.now()));
        Ok(if self.now() >= 30000 {
            self.changed.as_ref().unwrap_or(&self.initial)
        } else {
            &self.initial
        }
        .clone())
    }
}
impl QueueFacts for Fixture {
    fn gather(&self, spec: &QueueSpec, _extra: &[(String, String)]) -> QueueFactsRead {
        self.note(format!("gather {}", self.now()));
        QueueFactsRead::new(
            spec.projects()
                .iter()
                .map(|p| {
                    spec.entries()
                        .iter()
                        .filter(|e| e.project() == p.name())
                        .fold(ProjectFacts::new(p.name()), |f, e| {
                            f.with_item(
                                ItemFacts::new(e.item()).with_areas(Areas::named(&[e.item()])),
                            )
                        })
                })
                .collect(),
        )
    }
}
impl ItemLockList for Fixture {
    fn held_items(&self) -> Result<Vec<(String, String)>, ToolError> {
        self.note(format!("items {}", self.now()));
        Ok(if self.now() < self.hold_until {
            vec![("p1".into(), "999".into())]
        } else {
            vec![]
        })
    }
}
impl QueueLock for Fixture {
    fn take(&self, _since: Timestamp) -> Result<QueueLockTake, ToolError> {
        Ok(QueueLockTake::Taken(QueueLockGuard::new(
            Path::new("/q/q.toml.orq/queue.lock"),
            Box::new(|| {}),
        )))
    }
}
impl ProjectQueueLock for Fixture {
    fn take(
        &self,
        project: &QueueProject,
        file: &Path,
        since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError> {
        assert_eq!(file, Path::new(FILE));
        assert_eq!(since, t());
        let name = project.name().to_owned();
        self.note(format!("take {name} {}", self.now()));
        let path = project.path().unwrap().to_path_buf();
        self.note(format!(
            "take-path {name} {} {}",
            path.display(),
            self.now()
        ));
        if name == "p1" && self.fail {
            return Err(ToolError::Failed {
                what: "project queue lock".into(),
                detail: "denied".into(),
            });
        }
        if name == "p1" && self.now() < self.other_until {
            return Ok(ProjectLockTake::Other(other()));
        }
        let shared = self.shared.clone();
        Ok(ProjectLockTake::Taken(QueueLockGuard::new(
            &PathBuf::from(format!("/w/{name}/.git/orq/queue-project.lock")),
            Box::new(move || {
                let mut s = shared.lock().unwrap();
                let n = s.now;
                s.calls.push(format!("release {name} {n}"));
                s.calls
                    .push(format!("release-path {name} {} {n}", path.display()));
            }),
        )))
    }
}
impl Children for Fixture {
    fn spawn(&self, r: &ChildRequest) -> Result<u32, ToolError> {
        self.note(format!("spawn {} {} {}", r.project(), r.item(), self.now()));
        self.spawned.borrow_mut().push(r.clone());
        Ok(self.spawned.borrow().len() as u32)
    }
    fn try_wait(&self, pid: u32) -> Result<Option<ChildExit>, ToolError> {
        if self.now() >= self.children_until {
            self.note(format!("end {pid} {}", self.now()));
            Ok(Some(ChildExit::Code(0)))
        } else {
            Ok(None)
        }
    }
}
fn position(log: &[String], prefix: &str) -> usize {
    log.iter()
        .position(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix}: {log:?}"))
}
#[test]
fn the_queue_takes_each_project_before_it_plans_and_lets_go_when_it_ends() {
    let f = Fixture::new(&["p1", "p2"]);
    assert_eq!(f.run(true).0, QueueEnd::Once);
    let log = f.logs();
    for p in ["p1", "p2"] {
        assert_eq!(f.takes(p), [format!("take {p} 0")]);
        assert!(position(&log, &format!("take {p}")) < position(&log, "gather"));
        assert!(position(&log, &format!("take {p}")) < position(&log, "items"));
        let release = position(&log, &format!("release {p}"));
        assert!(release > log.iter().rposition(|l| l.starts_with("spawn")).unwrap());
        assert!(release > log.iter().rposition(|l| l.starts_with("end")).unwrap());
    }
    assert_eq!(f.spawned.borrow().len(), 2);
}
#[test]
fn a_project_another_queue_plans_starts_nothing_and_the_others_start() {
    let mut f = Fixture::new(&["p1", "p2"]);
    f.other_until = u64::MAX;
    let (_, lines) = f.run(true);
    assert_eq!(
        f.spawned
            .borrow()
            .iter()
            .map(|r| r.project())
            .collect::<Vec<_>>(),
        ["p2"]
    );
    assert!(lines.iter().any(|l| l == wait_line()), "{lines:?}");
    assert!(!f.logs().iter().any(|l| l.starts_with("release p1")));
    assert!(f.logs().iter().any(|l| l.starts_with("release p2")));
    let mut f = Fixture::new(&["p1"]);
    f.other_until = u64::MAX;
    let (end, lines) = f.run(false);
    assert_eq!(end, QueueEnd::Idle);
    assert_eq!(lines.first().unwrap(), wait_line());
    assert!(
        lines
            .last()
            .unwrap()
            .starts_with("shipmaster queue: done: no child runs")
    );
}
#[test]
fn a_project_added_to_the_file_is_taken_at_the_next_plan() {
    let mut f = Fixture::new(&["p1"]);
    f.changed = Some(spec(&["p1", "p2"]));
    f.hold_until = 30000;
    f.run(false);
    let log = f.logs();
    assert_eq!(f.takes("p1"), ["take p1 0"]);
    assert_eq!(f.takes("p2"), ["take p2 30000"]);
    assert!(position(&log, "read 30000") < position(&log, "take p2"));
    assert!(position(&log, "take p2") < position(&log, "spawn p2 902"));
}
#[test]
fn a_project_held_elsewhere_is_tried_again_at_each_plan() {
    let mut f = Fixture::new(&["p1"]);
    f.other_until = 30000;
    f.hold_until = 30000;
    let (_, lines) = f.run(false);
    assert_eq!(f.spawned.borrow().len(), 1);
    assert!(
        f.logs().contains(&"spawn p1 901 30000".to_string()),
        "{:?}",
        f.logs()
    );
    assert_eq!(f.takes("p1"), ["take p1 0", "take p1 30000"]);
    assert_eq!(lines.iter().filter(|l| *l == wait_line()).count(), 1);
    let mut f = Fixture::new(&["p1"]);
    f.other_until = 60000;
    f.hold_until = 60000;
    let (_, lines) = f.run(false);
    assert_eq!(
        f.takes("p1"),
        ["take p1 0", "take p1 30000", "take p1 60000"]
    );
    assert_eq!(lines.iter().filter(|l| *l == wait_line()).count(), 1);
}
#[test]
fn a_project_taken_out_of_the_file_is_let_go_at_the_next_plan() {
    for names in [&["p1"][..], &["p1", "p3"]] {
        let mut f = Fixture::new(&["p1", "p2"]);
        f.changed = Some(spec(names));
        f.hold_until = 30000;
        f.run(false);
        let log = f.logs();
        assert!(log.contains(&"release p2 30000".to_string()), "{log:?}");
        let release = position(&log, "release p2");
        assert!(position(&log, "read 30000") < release);
        assert!(release < log.iter().rposition(|l| l == "gather 30000").unwrap());
        assert_eq!(
            log.iter().filter(|l| l.starts_with("release p1")).count(),
            1
        );
        assert!(position(&log, "release p1") > release);
        if names.contains(&"p3") {
            assert!(release < position(&log, "take p3"));
        }
    }
}
#[test]
fn a_lock_that_cannot_be_taken_starts_nothing_fresh() {
    let mut f = Fixture::new(&["p1", "p2"]);
    f.fail = true;
    let (_, lines) = f.run(true);
    assert!(f.spawned.borrow().is_empty());
    assert!(lines.contains(&"shipmaster queue: project p1 cannot be read: its queue lock cannot be taken: project queue lock failed: denied; nothing fresh starts while it cannot".into()), "{lines:?}");
}
fn rows(id: &str) -> Vec<JournalRow> {
    [AttemptResult::Refused, AttemptResult::Ok]
        .into_iter()
        .enumerate()
        .flat_map(|(i, result)| {
            let key = AttemptKey::new(id, Phase::Red, i as u32 + 1);
            [
                JournalRow::Start(AttemptStart::new(
                    key.clone(),
                    &Role {
                        agent: "codex".into(),
                        model: None,
                        effort: None,
                    },
                    t(),
                    "none",
                )),
                JournalRow::End(AttemptEnd::new(key, t(), result)),
            ]
        })
        .collect()
}
#[test]
fn another_queue_holds_every_now_entry_of_its_project_only() {
    let entries: Vec<_> = [
        ("p1", "901", QueueList::Now),
        ("p1", "902", QueueList::Now),
        ("p1", "903", QueueList::Next),
        ("p2", "904", QueueList::Now),
        ("p1", "906", QueueList::Now),
        ("p1", "907", QueueList::Now),
        ("p1", "908", QueueList::Now),
        ("p1", "909", QueueList::Now),
        ("p1", "910", QueueList::Now),
    ]
    .into_iter()
    .map(|(p, i, l)| QueueEntry::new(p, i, l))
    .collect();
    let projects = [
        QueueProject::new("p1", 8).with_card_gate(),
        QueueProject::new("p2", 8),
    ];
    let pf = ProjectFacts::new("p1")
        .with_stale_base()
        .with_other_queue(other())
        .with_item(ItemFacts::new("901"))
        .with_item(ItemFacts::new("902").with_item_lock())
        .with_item(ItemFacts::new("903"))
        .with_item(
            ItemFacts::new("906")
                .with_worktree()
                .with_branch()
                .with_rows(&rows("906")),
        )
        .with_item(ItemFacts::new("907").with_branch())
        .with_item(ItemFacts::new("908").with_worktree().with_branch())
        .with_item(ItemFacts::new("909"))
        .with_item(ItemFacts::new("910").with_merged());
    let started = [StartedHere::new(
        QueueStart::new("p1", "909", StartKind::Fresh, Areas::whole()),
        false,
    )];
    let plan = plan_queue_failing_closed(
        &entries,
        &projects,
        &[pf, ProjectFacts::new("p2").with_item(ItemFacts::new("904"))],
        &QueueLimits::new(10, 4, 4),
        &started,
        false,
    );
    let states: Vec<_> = plan.entries().iter().map(|e| e.state().clone()).collect();
    assert_eq!(
        states,
        [
            EntryState::Waits(WaitReason::OtherQueue(other())),
            EntryState::Running,
            EntryState::Waits(WaitReason::NotInNow),
            EntryState::CanStart(StartKind::Fresh),
            EntryState::Waits(WaitReason::OtherQueue(other())),
            EntryState::WaitsForPerson(PersonReason::BranchExists),
            EntryState::WaitsForPerson(PersonReason::NoRows),
            EntryState::Waits(WaitReason::OtherQueue(other())),
            EntryState::Done,
        ]
    );
    for (file, pid, expected) in [
        ("/q/other.toml", Some(77), "/q/other.toml (pid 77)"),
        ("/q/lock", None, "/q/lock"),
        (
            "/q/o\nt\rh\ter\u{1b}.toml",
            Some(77),
            "/q/other.toml (pid 77)",
        ),
    ] {
        assert_eq!(
            wait_reason_text(&WaitReason::OtherQueue(OtherQueue::new(file, pid))),
            Some(format!(
                "waits: another shipmaster queue runs this project: {expected}"
            ))
        );
    }
}
#[test]
fn the_run_refusal_names_the_other_queue_with_its_code_and_args() {
    for (project, file, other_file, lock) in [
        ("p1", "/q/b.toml", "/q/a.toml", "/g/orq/queue-project.lock"),
        (
            "p\n1\t",
            "/q/b\r.toml",
            "/q/a\u{1b}.toml",
            "/g/orq/queue-\nproject.lock",
        ),
    ] {
        let r = project_in_other_queue_refusal(
            project,
            Path::new(file),
            &OtherQueue::new(other_file, Some(77)),
            Path::new(lock),
        );
        assert_eq!(
            r.text(),
            "shipmaster refused: project p1 is planned by another shipmaster queue: /q/a.toml (pid 77)\nWhy: /g/orq/queue-project.lock is held by the shipmaster queue of /q/a.toml, and one shipmaster queue plans a project at a time; this run would take its item lock and slots in /q/b.toml.orq\nNext: run the item from that queue, or wait for it to end, or run shipmaster run without --queue"
        );
        assert_eq!(r.code(), refusal_code::PROJECT_IN_OTHER_QUEUE);
        // The control-character row freezes the displayed lines; the ordinary row
        // freezes metadata. The item does not add a metadata escaping policy.
        if project == "p1" {
            assert_eq!(
                r.args()
                    .iter()
                    .map(|(k, v)| (*k, v.as_str()))
                    .collect::<Vec<_>>(),
                [
                    ("project", "p1"),
                    ("file", "/q/a.toml"),
                    ("path", "/g/orq/queue-project.lock")
                ]
            );
        }
    }
}

#[test]
fn a_project_whose_path_changes_lets_go_of_the_old_lock_and_takes_the_new() {
    let mut f = Fixture::new(&["p1"]);
    f.changed = Some(QueueSpec::new(
        Path::new(FILE),
        f.initial.entries(),
        &[QueueProject::new("p1", 4).with_path(Path::new("/w/moved-p1"))],
        f.initial.limits(),
        &[],
    ));
    f.hold_until = 30000;
    f.run(false);
    let log = f.logs();
    assert_eq!(f.takes("p1"), ["take p1 0", "take p1 30000"]);
    assert!(log.contains(&"take-path p1 /w/p1 0".to_string()), "{log:?}");
    let read = position(&log, "read 30000");
    let release = position(&log, "release-path p1 /w/p1 30000");
    let take = position(&log, "take-path p1 /w/moved-p1 30000");
    let gather = position(&log, "gather 30000");
    assert!(read < release, "{log:?}");
    assert!(release < take, "{log:?}");
    assert!(take < gather, "{log:?}");
}
