//! Item 163: the project's queue lock `<G>/orq/queue-project.lock`, an OS file lock whose
//! text names the queue file's canonical path, the project's name in it, the pid and since.
//! Only `shipmaster queue` takes it; `status` and `run` probe it with a shared lock.
use crate::ItemLockFiles;
use crate::queue_lock::{open_lock, open_to_read, read_text};
use serde_json::{Value, json};
use shipmaster_core::{
    ItemLockList, OtherQueue, ProjectLockTake, ProjectQueueRead, QueueLockGuard, Timestamp,
    ToolError,
};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

const NAME: &str = "queue-project.lock";
const VERSION: u64 = 1;
/// The most tries of a take while only readers hold the lock (choice 5).
const TRIES: u32 = 20;
const POLL: Duration = Duration::from_millis(50);

/// What a lock's text names, when it is a line shipmaster wrote.
struct Holder {
    file: String,
    project: String,
    pid: u32,
}

impl Holder {
    fn other(&self) -> OtherQueue {
        OtherQueue::new(&self.file, Some(self.pid))
    }
}

fn failed(e: ToolError) -> ToolError {
    match e {
        ToolError::Failed { detail, .. } => ToolError::Failed {
            what: "project queue lock".into(),
            detail,
        },
        other => other,
    }
}

fn holder(text: &[u8]) -> Option<Holder> {
    let (b'\n', body) = text.split_last()? else {
        return None;
    };
    if body.contains(&b'\n') {
        return None;
    }
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(body) else {
        return None;
    };
    if object.get("v").and_then(Value::as_u64) != Some(VERSION) {
        return None;
    }
    let file = object.get("file").and_then(Value::as_str)?;
    let project = object.get("project").and_then(Value::as_str)?;
    let pid = object
        .get("pid")
        .and_then(Value::as_u64)
        .filter(|pid| (2..=2_147_483_647).contains(pid))
        .and_then(|pid| u32::try_from(pid).ok())?;
    object
        .get("since")
        .and_then(Value::as_str)
        .and_then(Timestamp::parse)?;
    if !Path::new(file).is_absolute() || project.is_empty() {
        return None;
    }
    Some(Holder {
        file: file.into(),
        project: project.into(),
        pid,
    })
}

fn text_of(file: &File) -> Option<Holder> {
    read_text(file).and_then(|t| holder(&t))
}

fn name(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

/// Whether an item lock of `project` in the folder of `file` is held (choice 5). Item 164: a
/// file with a tombstone has no children; its import found every item lock free.
fn children_hold(file: &str, project: &str) -> Result<bool, ToolError> {
    if crate::imported::tombstone(Path::new(file)).is_some() {
        return Ok(false);
    }
    let mut folder = PathBuf::from(file).into_os_string();
    folder.push(".orq");
    let held = ItemLockFiles::new(Path::new(&folder)).held_items()?;
    Ok(held.iter().any(|(p, _)| p == project))
}

/// The project's queue lock, `<common_dir>/orq/queue-project.lock` (item 163).
pub struct ProjectQueueLockFile {
    folder: PathBuf,
}

impl ProjectQueueLockFile {
    /// Holds it; touches nothing.
    pub fn new(common_dir: &Path) -> Self {
        Self {
            folder: common_dir.join("orq"),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join(NAME)
    }

    /// The text's holder while another holder keeps the lock, held under a file other
    /// than `file`: its file and pid, or the lock's path and no pid for a text shipmaster did
    /// not write. Free, or only readers: `None`. Creates nothing and never waits.
    pub fn held_by_other(&self, file: &Path) -> Result<Option<OtherQueue>, ToolError> {
        Ok(self
            .probe(file)?
            .and_then(|(other, held)| held.then_some(other)))
    }

    /// One shared try: `Some((other, held))` for a text naming another file, or a held lock
    /// whose text shipmaster did not write; `held` tells whether a holder keeps it.
    fn probe(&self, file: &Path) -> Result<Option<(OtherQueue, bool)>, ToolError> {
        let Some(lock) = open_to_read(&self.folder, NAME).map_err(failed)? else {
            return Ok(None);
        };
        let held = match lock.try_lock_shared() {
            Ok(()) => false,
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(e)) => {
                return Err(failed(crate::queue_lock::failed(format!(
                    "cannot read {}: {e}",
                    self.path().display()
                ))));
            }
        };
        let found = text_of(&lock);
        if !held {
            let _ = lock.unlock();
        }
        Ok(match found {
            Some(h) if h.file == name(file) => None,
            Some(h) => Some((h.other(), held)),
            None if held => Some((OtherQueue::new(&name(&self.path()), None), true)),
            None => None,
        })
    }

    /// `status`'s read (choice 8): held by another file's queue, or free with a text naming
    /// another file whose item locks of the text's project are held.
    fn other_queue(&self, file: &Path) -> Result<Option<OtherQueue>, ToolError> {
        let Some(lock) = open_to_read(&self.folder, NAME).map_err(failed)? else {
            return Ok(None);
        };
        match lock.try_lock_shared() {
            Ok(()) => {
                let found = text_of(&lock);
                let _ = lock.unlock();
                match found {
                    Some(h) if h.file != name(file) => {
                        Ok(children_hold(&h.file, &h.project)?.then(|| h.other()))
                    }
                    _ => Ok(None),
                }
            }
            // Held by a queue at this try: its text decides, read on this descriptor. A
            // second try could find it released by a queue whose children still run.
            Err(TryLockError::WouldBlock) => Ok(match text_of(&lock) {
                Some(h) if h.file == name(file) => None,
                Some(h) => Some(h.other()),
                None => Some(OtherQueue::new(&name(&self.path()), None)),
            }),
            Err(TryLockError::Error(e)) => Err(failed(crate::queue_lock::failed(format!(
                "cannot read {}: {e}",
                self.path().display()
            )))),
        }
    }

    /// The take of choice 5.
    pub fn take(
        &self,
        project: &str,
        file: &Path,
        since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError> {
        if !self.folder.is_absolute() {
            return Err(failed(crate::queue_lock::failed(format!(
                "{} is not absolute",
                self.folder.display()
            ))));
        }
        let (lock, path) = open_lock(&self.folder, NAME).map_err(failed)?;
        let shown = path.display().to_string();
        let error = |what: &str, e: std::io::Error| {
            failed(crate::queue_lock::failed(format!("{what} {shown}: {e}")))
        };
        let mine = name(file);
        let mut tries = 0;
        loop {
            tries += 1;
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(error("cannot take", e)),
            }
            if lock.try_lock_shared().is_ok() {
                // Only readers: tried again.
                let _ = lock.unlock();
                if tries >= TRIES {
                    return Ok(ProjectLockTake::Other(OtherQueue::new(&shown, None)));
                }
                std::thread::sleep(POLL);
                continue;
            }
            return Ok(match text_of(&lock) {
                Some(h) if h.file == mine && h.pid == std::process::id() => {
                    ProjectLockTake::Taken(QueueLockGuard::new(&path, Box::new(|| {})))
                }
                Some(h) => ProjectLockTake::Other(h.other()),
                None => ProjectLockTake::Other(OtherQueue::new(&shown, None)),
            });
        }
        // Another file, or this one before the project was renamed in it.
        if let Some(h) = text_of(&lock).filter(|h| h.file != mine || h.project != project) {
            match children_hold(&h.file, &h.project) {
                Ok(false) => {}
                Ok(true) => {
                    let _ = lock.unlock();
                    return Ok(ProjectLockTake::Other(h.other()));
                }
                Err(e) => {
                    let _ = lock.unlock();
                    return Err(e);
                }
            }
        }
        let line = format!(
            "{}\n",
            json!({
                "v": VERSION,
                "file": mine,
                "project": project,
                "pid": std::process::id(),
                "since": since.to_string(),
            })
        );
        let written = lock
            .set_len(0)
            .and_then(|()| shipmaster_platform::write_all_at(&lock, line.as_bytes(), 0));
        if let Err(e) = written {
            let _ = lock.unlock();
            return Err(error("cannot write", e));
        }
        let release = Box::new(move || {
            let _ = lock.unlock();
            drop(lock);
        });
        Ok(ProjectLockTake::Taken(QueueLockGuard::new(&path, release)))
    }
}

/// `status`'s port (choice 8): the lock of `<common_dir>/orq/queue-project.lock`.
pub struct ProjectQueueFiles;
impl ProjectQueueRead for ProjectQueueFiles {
    fn other_queue(&self, common_dir: &Path, file: &Path) -> Result<Option<OtherQueue>, ToolError> {
        ProjectQueueLockFile::new(common_dir).other_queue(file)
    }
}
