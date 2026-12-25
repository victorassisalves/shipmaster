//! Item 164: the import marks and descriptor-lock boundaries.
use serde_json::{Value, json};
use shipmaster_adapter_journal::{
    AnswerFiles, ProjectQueueFiles, ProjectQueueLockFile, QueueLockFile, imported_queue,
};
use shipmaster_core::*;
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};
struct Case(PathBuf);
impl Case {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(parent).unwrap();
        let p = parent.join(format!(
            "164-import-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p.canonicalize().unwrap())
    }
    fn file(&self) -> PathBuf {
        self.0.join("b.orq")
    }
    fn folder(&self) -> PathBuf {
        self.0.join("b.orq.orq")
    }
    fn moved(&self) -> PathBuf {
        self.0.join("b.orq.orq.imported")
    }
    fn to(&self) -> PathBuf {
        self.0.join("queue.toml")
    }
    fn line(&self) -> String {
        line(&self.to())
    }
    fn marker(&self) {
        fs::create_dir_all(self.folder()).unwrap();
        fs::write(self.folder().join("imported"), self.line()).unwrap();
    }
    fn expect(&self, to: Option<&Path>, finished: bool) {
        assert_eq!(
            imported_queue(&self.file()),
            Some(ImportedQueue::new(to, finished))
        );
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.folder(), fs::Permissions::from_mode(0o700));
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn line(to: &Path) -> String {
    format!(
        "{}\n",
        json!({"v":1,"imported_to":to,"at":"2026-12-25T10:00:00.000Z"})
    )
}
fn t() -> Timestamp {
    Timestamp::from_unix_millis(0)
}
fn hold(path: &Path) -> File {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    f.try_lock().unwrap();
    f
}
fn refused<T: std::fmt::Debug>(r: Result<T, ToolError>, file: &Path) {
    match r {
        Err(ToolError::Refused(r)) => {
            assert_eq!(r.code(), "queue_file_imported");
            assert_eq!(r.args()[0], ("file", file.display().to_string()));
        }
        other => panic!("expected imported refusal, got {other:?}"),
    }
}
#[test]
fn a_file_with_no_mark_is_not_imported() {
    let c = Case::new();
    assert_eq!(imported_queue(&c.file()), None);
    assert!(!c.folder().exists());
    fs::create_dir(c.folder()).unwrap();
    fs::write(c.folder().join("state"), "keep").unwrap();
    fs::create_dir(c.moved()).unwrap();
    assert_eq!(imported_queue(&c.file()), None);
    assert_eq!(fs::read_dir(c.folder()).unwrap().count(), 1);
    fs::remove_dir_all(c.folder()).unwrap();
    let valid = c.line();
    let mut v: Value = serde_json::from_str(&valid).unwrap();
    v["v"] = json!(2);
    let mut relative: Value = serde_json::from_str(&valid).unwrap();
    relative["imported_to"] = json!("relative.toml");
    let mut bad_at: Value = serde_json::from_str(&valid).unwrap();
    bad_at["at"] = json!("yesterday");
    for text in [
        String::new(),
        "not json\n".into(),
        format!("{v}\n"),
        format!("{relative}\n"),
        format!("{valid}{valid}"),
        valid.trim_end().into(),
        format!("{bad_at}\n"),
        format!("{}{}\n", valid.trim_end(), " ".repeat(4096)),
    ] {
        fs::write(c.folder(), &text).unwrap();
        assert_eq!(imported_queue(&c.file()), None, "{text:?}");
        assert_eq!(fs::read_to_string(c.folder()).unwrap(), text);
    }
    fs::remove_file(c.folder()).unwrap();
    fs::write(c.to(), &valid).unwrap();
    symlink(c.to(), c.folder()).unwrap();
    assert_eq!(imported_queue(&c.file()), None);
}
#[test]
fn a_marker_counts_whatever_it_holds() {
    for kind in [
        "good",
        "finished-target",
        "torn",
        "directory",
        "dangling",
        "link",
    ] {
        let c = Case::new();
        c.marker();
        let marker = c.folder().join("imported");
        let known = matches!(kind, "good" | "finished-target");
        if kind == "finished-target" {
            fs::write(c.to(), "queue").unwrap();
        }
        if !known {
            fs::remove_file(&marker).unwrap();
            match kind {
                "torn" => fs::write(&marker, "{\"v\":1,").unwrap(),
                "directory" => fs::create_dir(&marker).unwrap(),
                "dangling" => symlink("missing", &marker).unwrap(),
                "link" => {
                    fs::write(c.to(), c.line()).unwrap();
                    symlink(c.to(), &marker).unwrap();
                }
                _ => unreachable!(),
            }
        }
        let to = c.to();
        c.expect(if known { Some(&to) } else { None }, false);
    }
    let c = Case::new();
    c.marker();
    fs::set_permissions(c.folder(), fs::Permissions::from_mode(0o0)).unwrap();
    let result = imported_queue(&c.file());
    fs::set_permissions(c.folder(), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result, None);
}
#[test]
fn a_tombstone_is_finished_only_with_the_installation_file_there() {
    for kind in ["file", "missing", "directory", "link", "extra", "4096"] {
        let c = Case::new();
        let mut text = c.line();
        match kind {
            "file" | "extra" | "4096" => fs::write(c.to(), "queue").unwrap(),
            "directory" => fs::create_dir(c.to()).unwrap(),
            "link" => {
                let target = c.0.join("target");
                fs::write(&target, "queue").unwrap();
                symlink(target, c.to()).unwrap();
            }
            _ => {}
        }
        if kind == "extra" {
            let mut v: Value = serde_json::from_str(&text).unwrap();
            v["extra"] = json!(true);
            text = format!("{v}\n");
        }
        if kind == "4096" {
            text = format!("{}{}\n", text.trim_end(), " ".repeat(4096 - text.len()));
            assert_eq!(text.len(), 4096);
        }
        fs::write(c.folder(), text).unwrap();
        c.expect(Some(&c.to()), matches!(kind, "file" | "extra" | "4096"));
    }
}
#[test]
fn the_folder_moved_aside_counts_until_the_tombstone_is_there() {
    let c = Case::new();
    fs::create_dir(c.moved()).unwrap();
    fs::write(c.moved().join("imported"), c.line()).unwrap();
    c.expect(Some(&c.to()), false);
    fs::create_dir(c.folder()).unwrap();
    c.expect(Some(&c.to()), false);
    let other = c.0.join("other.toml");
    fs::write(c.folder().join("imported"), line(&other)).unwrap();
    c.expect(Some(&other), false);
    fs::remove_dir_all(c.folder()).unwrap();
    fs::write(c.to(), "queue").unwrap();
    fs::write(c.folder(), c.line()).unwrap();
    c.expect(Some(&c.to()), true);
}
#[test]
fn the_queue_lock_is_not_kept_on_an_imported_file() {
    let c = Case::new();
    let lock = QueueLockFile::new(&c.folder());
    let guard = match lock.take(t()).unwrap() {
        QueueLockTake::Taken(g) => g,
        x => panic!("{x:?}"),
    };
    drop(guard);
    let path = c.folder().join("queue.lock");
    let before = fs::read(&path).unwrap();
    c.marker();
    refused(lock.take(t()), &c.file());
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(hold(&path));
    let held = hold(&path);
    refused(lock.take(t()), &c.file());
    drop(held);
    fs::remove_dir_all(c.folder()).unwrap();
    fs::write(c.folder(), c.line()).unwrap();
    refused(lock.take(t()), &c.file());
}
#[test]
fn an_answer_is_not_appended_to_an_imported_file() {
    let c = Case::new();
    let store = AnswerFiles::new(&c.folder());
    let answer = PendingAnswer::new("p1/901/no_rows", None, PendingChoice::Retry, t());
    store.append(&answer).unwrap();
    let path = c.folder().join("answers.jsonl");
    let before = fs::read(&path).unwrap();
    c.marker();
    refused(store.append(&answer), &c.file());
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(hold(&path));
    let held = hold(&path);
    refused(store.append(&answer), &c.file());
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(held);
    fs::remove_dir_all(c.folder()).unwrap();
    let before = c.line();
    fs::write(c.folder(), &before).unwrap();
    refused(store.append(&answer), &c.file());
    assert_eq!(fs::read_to_string(c.folder()).unwrap(), before);
}
#[test]
fn a_project_lock_naming_an_imported_file_has_no_children() {
    for finished in [false, true] {
        let c = Case::new();
        let b = c.0.join("b.toml");
        fs::write(c.folder(), c.line()).unwrap();
        if finished {
            fs::write(c.to(), "queue").unwrap();
        }
        let lock = ProjectQueueLockFile::new(&c.0);
        fs::create_dir(c.0.join("orq")).unwrap();
        let path = c.0.join("orq/queue-project.lock");
        let text = format!(
            "{}\n",
            json!({"v":1,"file":c.file(),"project":"p1","pid":77,"since":t().to_string()})
        );
        fs::write(&path, &text).unwrap();
        assert_eq!(ProjectQueueFiles.other_queue(&c.0, &b).unwrap(), None);
        let guard = match lock.take("p1", &b, t()).unwrap() {
            ProjectLockTake::Taken(g) => g,
            x => panic!("{x:?}"),
        };
        drop(guard);
        let v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["file"], json!(b));
        fs::write(&path, &text).unwrap();
        let held = hold(&path);
        assert_eq!(
            ProjectQueueFiles.other_queue(&c.0, &b).unwrap(),
            Some(OtherQueue::new(c.file().to_str().unwrap(), Some(77)))
        );
        drop(held);
        fs::write(c.folder(), "not a tombstone\n").unwrap();
        assert!(ProjectQueueFiles.other_queue(&c.0, &b).is_err());
        assert!(lock.take("p1", &b, t()).is_err());
        fs::remove_file(c.folder()).unwrap();
        c.marker();
        fs::create_dir(c.folder().join("items")).unwrap();
        let item = c.folder().join("items/p1-901.lock");
        fs::write(&item, "held").unwrap();
        let held = hold(&item);
        assert_eq!(
            ProjectQueueFiles.other_queue(&c.0, &b).unwrap(),
            Some(OtherQueue::new(c.file().to_str().unwrap(), Some(77)))
        );
        assert!(matches!(
            lock.take("p1", &b, t()).unwrap(),
            ProjectLockTake::Other(_)
        ));
        drop(held);
    }
}
