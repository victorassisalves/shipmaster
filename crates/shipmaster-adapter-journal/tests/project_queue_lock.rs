//! Item 163: real descriptor locks, without external tools or a queue process.
#![cfg(unix)]
use serde_json::{Value, json};
use shipmaster_adapter_journal::{ProjectQueueFiles, ProjectQueueLockFile};
use shipmaster_core::{OtherQueue, ProjectLockTake, ProjectQueueRead, QueueLockGuard, Timestamp};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(parent).unwrap();
        let path = parent.join(format!(
            "163-journal-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    fn lock(&self) -> ProjectQueueLockFile {
        ProjectQueueLockFile::new(&self.0)
    }
    fn path(&self) -> PathBuf {
        self.0.join("orq/queue-project.lock")
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn write(&self, file: &Path, project: &str, pid: u32) -> Vec<u8> {
        fs::create_dir_all(self.0.join("orq")).unwrap();
        let bytes = format!(
            "{}\n",
            json!({"v":1,"file":file,"project":project,"pid":pid,"since":t().to_string()})
        )
        .into_bytes();
        fs::write(self.path(), &bytes).unwrap();
        bytes
    }
    fn read(&self, file: &Path) -> Option<OtherQueue> {
        ProjectQueueFiles.other_queue(&self.0, file).unwrap()
    }
    fn item(&self, file: &Path, name: &str) -> File {
        let path = PathBuf::from(format!("{}.orq/items/{name}.lock", file.display()));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "not needed by the held-item listing\n").unwrap();
        exclusive(&path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn t() -> Timestamp {
    Timestamp::from_unix_millis(1796565787120)
}
fn taken(value: ProjectLockTake) -> QueueLockGuard {
    match value {
        ProjectLockTake::Taken(g) => g,
        other => panic!("expected Taken, got {other:?}"),
    }
}
fn other(value: ProjectLockTake, file: &Path, pid: Option<u32>) {
    match value {
        ProjectLockTake::Other(value) => {
            assert_eq!(value, OtherQueue::new(file.to_str().unwrap(), pid))
        }
        value => panic!("expected Other, got {value:?}"),
    }
}
fn exclusive(path: &Path) -> File {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    f.try_lock().unwrap();
    f
}
fn free(path: &Path) {
    drop(exclusive(path));
}
#[test]
fn a_take_writes_the_file_its_project_name_the_pid_and_since_and_holds() {
    let f = Fixture::new();
    let lock = f.lock();
    let a = f.file("a.toml");
    let b = f.file("b.toml");
    assert_eq!(lock.path(), f.path());
    assert!(!f.0.join("orq").exists());
    let g = taken(lock.take("pa", &a, t()).unwrap());
    assert_eq!(g.path(), f.path());
    assert_eq!(
        fs::metadata(f.path()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let bytes = fs::read(f.path()).unwrap();
    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"v":1,"file":a,"project":"pa","pid":std::process::id(),"since":t().to_string()})
    );
    let expected = Some(OtherQueue::new(
        a.to_str().unwrap(),
        Some(std::process::id()),
    ));
    assert_eq!(lock.held_by_other(&b).unwrap(), expected);
    assert_eq!(f.read(&b), expected);
    assert_eq!(lock.held_by_other(&a).unwrap(), None);
    assert_eq!(f.read(&a), None);
    other(
        lock.take("p1", &b, t()).unwrap(),
        &a,
        Some(std::process::id()),
    );
    let alias = taken(lock.take("second-name", &a, t()).unwrap());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    drop(alias);
    assert!(
        File::open(f.path()).unwrap().try_lock().is_err(),
        "the first guard still holds it"
    );
    drop(g);
    free(&f.path());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    drop(taken(lock.take("p1", &b, t()).unwrap()));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(f.path()).unwrap()).unwrap()["file"],
        json!(b)
    );
    let bytes = f.write(&a, "pa", 4242);
    let holder = exclusive(&f.path());
    other(lock.take("pa", &a, t()).unwrap(), &a, Some(4242));
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    drop(holder);
    assert_eq!(
        fs::metadata(f.0.join("orq")).unwrap().permissions().mode() & 0o777,
        0o700
    );
    drop(taken(lock.take(&"p".repeat(300), &a, t()).unwrap()));
    drop(taken(lock.take("p", &b, t()).unwrap()));
    let bytes = fs::read(f.path()).unwrap();
    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"v":1,"file":b,"project":"p","pid":std::process::id(),"since":t().to_string()})
    );
}
#[test]
fn a_take_waits_while_the_children_of_the_file_its_text_names_hold_the_project() {
    let f = Fixture::new();
    let a = f.file("a.toml");
    let b = f.file("b.toml");
    let lock = f.lock();
    let unrelated = f.item(&a, "p1-901");
    let prefix = f.item(&a, "pa-2-901");
    f.write(&a, "pa", 77);
    assert_eq!(f.read(&b), None);
    drop(taken(lock.take("p1", &b, t()).unwrap()));
    let bytes = f.write(&a, "pa", 77);
    let child = f.item(&a, "pa-901");
    let expected = Some(OtherQueue::new(a.to_str().unwrap(), Some(77)));
    assert_eq!(f.read(&b), expected);
    assert_eq!(
        lock.held_by_other(&b).unwrap(),
        None,
        "run probes only the live queue"
    );
    other(lock.take("p1", &b, t()).unwrap(), &a, Some(77));
    free(&f.path());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    assert_eq!(f.read(&a), None);
    drop(taken(lock.take("pa", &a, t()).unwrap()));
    drop(child);
    drop(taken(lock.take("p1", &b, t()).unwrap()));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(f.path()).unwrap()).unwrap()["project"],
        "p1"
    );
    drop((unrelated, prefix));
    let items = PathBuf::from(format!("{}.orq/items", a.display()));
    fs::remove_dir_all(&items).unwrap();
    fs::write(&items, "not a folder").unwrap();
    let bytes = f.write(&a, "pa", 77);
    assert!(lock.take("p1", &b, t()).is_err());
    free(&f.path());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    assert!(ProjectQueueFiles.other_queue(&f.0, &b).is_err());
}
#[test]
fn a_read_creates_nothing_and_a_take_waits_for_a_reader_only() {
    let f = Fixture::new();
    let a = f.file("a.toml");
    let b = f.file("b.toml");
    let lock = f.lock();
    assert_eq!(lock.held_by_other(&b).unwrap(), None);
    assert_eq!(f.read(&b), None);
    assert!(!f.0.join("orq").exists());
    f.write(&a, "pa", 77);
    let reader = File::open(f.path()).unwrap();
    reader.lock_shared().unwrap();
    let released = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(reader);
    });
    let result = lock.take("p1", &b, t()).unwrap();
    released.join().unwrap();
    drop(taken(result));
    f.write(&a, "pa", 77);
    let reader = File::open(f.path()).unwrap();
    reader.lock_shared().unwrap();
    let before = Instant::now();
    other(lock.take("p1", &b, t()).unwrap(), &f.path(), None);
    assert!(before.elapsed() >= Duration::from_millis(500));
    assert_eq!(lock.held_by_other(&b).unwrap(), None);
    assert_eq!(
        f.read(&b),
        None,
        "a shared reader is not the stale text's queue"
    );
    drop(reader);
    fs::write(f.path(), "not json\n").unwrap();
    let holder = exclusive(&f.path());
    assert_eq!(
        lock.held_by_other(&b).unwrap(),
        Some(OtherQueue::new(f.path().to_str().unwrap(), None))
    );
    other(lock.take("p1", &b, t()).unwrap(), &f.path(), None);
    drop(holder);
}
#[test]
fn a_link_in_place_of_the_lock_or_its_folder_is_refused() {
    let f = Fixture::new();
    let target = f.file("target");
    fs::write(&target, "keep these bytes").unwrap();
    fs::create_dir(f.0.join("orq")).unwrap();
    symlink(&target, f.path()).unwrap();
    let a = f.file("a.toml");
    assert!(f.lock().take("p1", &a, t()).is_err());
    assert!(f.lock().held_by_other(&a).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"keep these bytes");
    fs::remove_file(f.path()).unwrap();
    fs::remove_dir(f.0.join("orq")).unwrap();
    let folder = f.file("target-folder");
    fs::create_dir(&folder).unwrap();
    symlink(&folder, f.0.join("orq")).unwrap();
    assert!(f.lock().take("p1", &a, t()).is_err());
    assert!(fs::read_dir(folder).unwrap().next().is_none());
}

#[test]
fn a_renamed_project_waits_for_the_children_of_its_old_name() {
    let f = Fixture::new();
    let a = f.file("a.toml");
    fs::write(&a, "").unwrap();
    let a = a.canonicalize().unwrap();
    let b = f.file("b.toml");
    let lock = f.lock();
    let bytes = f.write(&a, "old", 77);
    let child = f.item(&a, "old-901");
    let renamed_child = f.item(&a, "new-902");
    let unrelated = f.item(&a, "third-903");

    other(lock.take("new", &a, t()).unwrap(), &a, Some(77));
    free(&f.path());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
    assert_eq!(lock.held_by_other(&a).unwrap(), None);
    assert_eq!(
        f.read(&b),
        Some(OtherQueue::new(a.to_str().unwrap(), Some(77)))
    );
    drop(taken(lock.take("old", &a, t()).unwrap()));

    // Restore the kept line after the old name's successful take rewrote it.
    f.write(&a, "old", 77);
    drop(child);
    drop(taken(lock.take("new", &a, t()).unwrap()));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(f.path()).unwrap()).unwrap()["project"],
        "new"
    );
    drop((renamed_child, unrelated));

    let items = PathBuf::from(format!("{}.orq/items", a.display()));
    fs::remove_dir_all(&items).unwrap();
    fs::write(&items, "not a folder").unwrap();
    let bytes = f.write(&a, "old", 77);
    assert!(lock.take("new", &a, t()).is_err());
    free(&f.path());
    assert_eq!(fs::read(f.path()).unwrap(), bytes);
}
