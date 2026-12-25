//! Item 164: imported queue refusals and propagation through the queue port.
use shipmaster_core::*;
use std::{path::Path, time::Duration};

fn check(file: &str, to: Option<&str>, finished: bool, expected: &str) {
    let imported = ImportedQueue::new(to.map(Path::new), finished);
    assert_eq!(imported.clone(), imported);
    assert_eq!(imported.to(), to.map(Path::new));
    let refusal = queue_file_imported_refusal(Path::new(file), &imported);
    assert_eq!(refusal.text(), expected);
    assert_eq!(refusal.code(), "queue_file_imported");
    assert_eq!(refusal_code::QUEUE_FILE_IMPORTED, "queue_file_imported");
    assert_eq!(refusal_arg::IMPORTED_TO, "imported_to");
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    let mut args = vec![("file", clean(file))];
    if let Some(to) = to {
        args.push(("imported_to", clean(to)));
    }
    assert_eq!(refusal.args(), args);
}
#[test]
fn the_refusal_of_a_finished_import_names_the_installation_queue() {
    for (file, to) in [
        ("/old.toml", "/data/queue.toml"),
        ("/o\nld\u{7f}.toml", "/da\tta/queue.toml"),
    ] {
        check(
            file,
            Some(to),
            true,
            "shipmaster refused: queue file /old.toml was imported into the installation queue\nWhy: its entries and its state moved to /data/queue.toml, and /old.toml stays as it was, so a read of it would show a stopped copy and a write to it would be lost\nNext: run the command again without the file, which uses the installation queue; for shipmaster run, give --queue with no value",
        );
    }
    assert!(ImportedQueue::new(Some(Path::new("/data/queue.toml")), true).finished());
}
#[test]
fn the_refusal_of_an_unfinished_import_says_how_to_finish_it() {
    for (to, finished) in [
        (None, false),
        (None, true),
        (Some("/data/queue.toml"), false),
    ] {
        check(
            "/old q's.toml",
            to,
            finished,
            "shipmaster refused: queue file /old q's.toml is being imported into the installation queue\nWhy: shipmaster queue import began on it and has not ended, so nothing may read or write its state meanwhile\nNext: wait for that import to end; if none runs, finish it with shipmaster queue import '/old q'\\''s.toml'",
        );
    }
    assert!(!ImportedQueue::new(Some(Path::new("/data/queue.toml")), false).finished());
}
struct Ports(Refusal);
impl QueueLock for Ports {
    fn take(&self, _: Timestamp) -> Result<QueueLockTake, ToolError> {
        Err(ToolError::Refused(self.0.clone()))
    }
}
impl QueueSource for Ports {
    fn read(&self, _: &Path) -> Result<QueueSpec, QueueRefused> {
        panic!("source read after refusal")
    }
}
impl QueueFacts for Ports {
    fn gather(&self, _: &QueueSpec, _: &[(String, String)]) -> QueueFactsRead {
        panic!("facts read after refusal")
    }
}
impl ItemLockList for Ports {
    fn held_items(&self) -> Result<Vec<(String, String)>, ToolError> {
        panic!("item locks read after refusal")
    }
}
impl Children for Ports {
    fn spawn(&self, _: &ChildRequest) -> Result<u32, ToolError> {
        panic!("child started after refusal")
    }
    fn try_wait(&self, _: u32) -> Result<Option<ChildExit>, ToolError> {
        panic!("child polled after refusal")
    }
}
impl Clock for Ports {
    fn sleep(&self, _: Duration) {
        panic!("refusal retried")
    }
}
impl WallClock for Ports {
    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(0)
    }
}
impl ProjectQueueLock for Ports {
    fn take(&self, _: &QueueProject, _: &Path, _: Timestamp) -> Result<ProjectLockTake, ToolError> {
        panic!("project lock taken after refusal")
    }
}
#[test]
fn a_queue_lock_that_refuses_ends_the_queue_with_that_refusal() {
    for once in [false, true] {
        // Construct independently of the refusal-builder stub: this tests propagation.
        let refusal = Refusal::new("shipmaster", "import in progress", "wait", "finish it")
            .with_code(refusal_code::QUEUE_FILE_IMPORTED)
            .with_arg("file", "/old.toml")
            .with_arg("imported_to", "/data/queue.toml");
        let p = Ports(refusal.clone());
        let spec = QueueSpec::new(
            Path::new("/old.toml"),
            &[QueueEntry::new("p1", "901", QueueList::Now)],
            &[QueueProject::new("p1", 1).with_path(Path::new("/p1"))],
            QueueLimits::new(1, 1, 1),
            &[],
        );
        let ports = QueuePorts::new(&p, &p, &p, &p, &p, &p, &p).with_project_locks(&p);
        let mut lines = vec![];
        assert_eq!(
            queue_loop(&spec, once, &ports, &mut |s| lines.push(s.to_owned())),
            Err(refusal)
        );
        assert!(lines.is_empty());
    }
}
