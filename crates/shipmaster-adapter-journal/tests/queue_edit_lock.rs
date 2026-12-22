//! Item 152: the edit lock is independent of the running queue's lock.
#![cfg(unix)]
use shipmaster_adapter_journal::{QueueEditLock, QueueLockFile};
use shipmaster_core::{QueueLock, QueueLockTake, Timestamp, ToolError};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("item152-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn failed(detail: String) -> ToolError {
    ToolError::Failed {
        what: "queue lock".into(),
        detail,
    }
}

#[test]
fn the_edit_lock_is_its_own_file_and_waits_for_another_holder() {
    let root = Folder::new("lock");
    let folder = root.0.join("q.toml.orq");
    let lock = QueueEditLock::new(&folder);
    let first = lock.hold(Duration::ZERO);
    assert!(first.is_ok(), "{:?}", first.err());
    let first = first.unwrap();
    assert_eq!(
        fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(folder.join("queue-edit.lock").is_file());
    assert!(!folder.join("queue.lock").exists());
    let before = Instant::now();
    assert_eq!(
        QueueEditLock::new(&folder)
            .hold(Duration::from_secs(1))
            .err(),
        Some(failed(format!(
            "another shipmaster item ready held {} for 1 s",
            folder.join("queue-edit.lock").display()
        )))
    );
    assert!(before.elapsed() >= Duration::from_secs(1));
    let other_folder = folder.clone();
    let (started, ready) = mpsc::channel();
    let (acquired, received) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        started.send(()).unwrap();
        let result = QueueEditLock::new(&other_folder).hold(Duration::from_secs(5));
        acquired.send(result.is_ok()).unwrap();
        result
    });
    ready.recv().unwrap();
    assert!(matches!(
        received.recv_timeout(Duration::from_millis(150)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    drop(first);
    assert!(received.recv_timeout(Duration::from_secs(5)).unwrap());
    drop(waiter.join().unwrap().unwrap());
    let queue = QueueLockFile::new(&folder);
    let queue_guard = match queue
        .take(Timestamp::from_unix_millis(1796565787120))
        .unwrap()
    {
        QueueLockTake::Taken(guard) => guard,
        other => panic!("expected queue lock: {other:?}"),
    };
    let edit_guard = lock.hold(Duration::ZERO).unwrap();
    assert_eq!(queue.probe(), Ok(true));
    drop(edit_guard);
    assert_eq!(queue.probe(), Ok(true));
    drop(queue_guard);
    drop(lock.hold(Duration::ZERO).unwrap());
}

#[test]
fn a_link_in_place_of_the_lock_or_its_folder_is_refused() {
    let root = Folder::new("links");
    let folder = root.0.join("q.toml.orq");
    let target = root.0.join("target");
    fs::create_dir(&folder).unwrap();
    fs::write(&target, "untouched").unwrap();
    symlink(&target, folder.join("queue-edit.lock")).unwrap();
    let error = QueueEditLock::new(&folder).hold(Duration::ZERO).err();
    assert!(
        matches!(error, Some(ToolError::Failed { ref what, ref detail }) if what == "queue lock" && detail.starts_with("cannot take ")),
        "{error:?}"
    );
    assert_eq!(fs::read(&target).unwrap(), b"untouched");
    assert!(
        fs::symlink_metadata(folder.join("queue-edit.lock"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    fs::remove_file(folder.join("queue-edit.lock")).unwrap();
    fs::remove_dir(&folder).unwrap();
    let destination = root.0.join("elsewhere");
    fs::create_dir(&destination).unwrap();
    symlink(&destination, &folder).unwrap();
    assert_eq!(
        QueueEditLock::new(&folder).hold(Duration::ZERO).err(),
        Some(failed(format!("{} is a symlink", folder.display())))
    );
    assert!(fs::read_dir(&destination).unwrap().next().is_none());
    assert!(
        fs::symlink_metadata(&folder)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}
