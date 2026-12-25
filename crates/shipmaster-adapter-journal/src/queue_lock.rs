//! Item 030: the queue lock of one queue file, an OS file lock on `<folder>/queue.lock`,
//! whose text names the holder's pid and since. The text is kept after a release; the next
//! take rewrites it whole.

use serde_json::{Value, json};
use shipmaster_core::{QueueLock, QueueLockGuard, QueueLockTake, Timestamp, ToolError};
use shipmaster_platform::OpenFlags;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The holder line's schema version.
const VERSION: u64 = 1;
/// The longest holder text accepted; one more byte is read to tell a longer one.
const MAX_TEXT: u64 = 4096;

/// Item 152: the short-lived lock of an edit of the queue file, `<folder>/queue-edit.lock`,
/// apart from the running queue's `queue.lock`.
pub struct QueueEditLock {
    folder: PathBuf,
}

/// Holds the edit lock until dropped.
pub struct QueueEditGuard {
    _file: Option<File>,
}

impl QueueEditLock {
    /// Holds it; touches nothing. `folder`: `QueueSpec::folder()`.
    pub fn new(folder: &Path) -> QueueEditLock {
        Self {
            folder: folder.into(),
        }
    }

    /// Takes the lock, trying every 50 ms until `wait` has passed.
    pub fn hold(&self, wait: Duration) -> Result<QueueEditGuard, ToolError> {
        let (file, path) = open_lock(&self.folder, "queue-edit.lock")?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(QueueEditGuard { _file: Some(file) }),
                Err(TryLockError::WouldBlock) => {
                    let waited = start.elapsed();
                    if waited >= wait {
                        return Err(failed(format!(
                            "another shipmaster item ready held {} for {} s",
                            path.display(),
                            wait.as_secs()
                        )));
                    }
                    std::thread::sleep((wait - waited).min(Duration::from_millis(50)));
                }
                Err(TryLockError::Error(e)) => {
                    return Err(failed(format!("cannot take {}: {e}", path.display())));
                }
            }
        }
    }
}

/// `<folder>/<name>` opened to read and write, made when missing, with its folder (mode 0700);
/// a link in place of either refused.
pub(crate) fn open_lock(folder: &Path, name: &str) -> Result<(File, PathBuf), ToolError> {
    match shipmaster_platform::create_private_dir(folder) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => {
            return Err(failed(format!("cannot create {}: {e}", folder.display())));
        }
    }
    shipmaster_platform::links::real_root(folder).map_err(failed)?;
    match fs::metadata(folder) {
        Ok(meta) if meta.is_dir() => {}
        _ => return Err(failed(format!("{} is not a folder", folder.display()))),
    }
    let path = folder.join(name);
    let shown = path.display();
    let cannot_take = |e: std::io::Error| failed(format!("cannot take {shown}: {e}"));
    let not_regular = || failed(format!("cannot take {shown}: not a regular file"));
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(cannot_take(e)),
    }
    let file = shipmaster_platform::open(
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false),
        &path,
        OpenFlags {
            private: true,
            ..crate::NO_FOLLOW
        },
    )
    .map_err(|e| {
        if shipmaster_platform::links::is_loop(&e) {
            not_regular()
        } else {
            cannot_take(e)
        }
    })?;
    match file.metadata() {
        Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
        Ok(_) => {}
        Err(e) => return Err(cannot_take(e)),
    }
    Ok((file, path))
}

/// The pid and time named by a queue lock's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueHolder {
    pub pid: u32,
    pub since: Timestamp,
}

/// The queue lock `<folder>/queue.lock` (item 030).
pub struct QueueLockFile {
    folder: PathBuf,
}

impl QueueLockFile {
    /// Holds it; touches nothing. `folder`: `QueueSpec::folder()`, absolute.
    pub fn new(folder: &Path) -> QueueLockFile {
        Self {
            folder: folder.into(),
        }
    }

    /// Item 143: whether a queue holds the lock, by one try of a shared lock that is let go
    /// at once. No file, or only readers: `false`. Creates nothing and never waits.
    pub fn probe(&self) -> Result<bool, ToolError> {
        let Some(file) = self.open_to_read()? else {
            return Ok(false);
        };
        let path = self.folder.join("queue.lock");
        match file.try_lock_shared() {
            Ok(()) => {
                let _ = file.unlock();
                Ok(false)
            }
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(e)) => {
                Err(failed(format!("cannot read {}: {e}", path.display())))
            }
        }
    }

    /// Item 143: the pid and since the lock's text names, held or not; takes no lock.
    pub fn holder(&self) -> Option<QueueHolder> {
        let file = self.open_to_read().ok()??;
        let (pid, since) = read_text(&file).and_then(|t| holder(&t))?;
        Some(QueueHolder { pid, since })
    }

    fn open_to_read(&self) -> Result<Option<File>, ToolError> {
        open_to_read(&self.folder, "queue.lock")
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// `<folder>/<name>` opened to read, a regular file and no link; `None` when it or its
/// folder is missing. Creates nothing (items 030 and 163).
pub(crate) fn open_to_read(folder: &Path, name: &str) -> Result<Option<File>, ToolError> {
    shipmaster_platform::links::real_root(folder).map_err(failed)?;
    let path = folder.join(name);
    let shown = path.display();
    let cannot_read = |e: std::io::Error| failed(format!("cannot read {shown}: {e}"));
    let not_regular = || failed(format!("cannot read {shown}: not a regular file"));
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
        Ok(_) => {}
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(cannot_read(e)),
    }
    let file = match shipmaster_platform::open(
        OpenOptions::new().read(true),
        &path,
        crate::NO_FOLLOW_NO_WAIT,
    ) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if shipmaster_platform::links::is_loop(&e) => return Err(not_regular()),
        Err(e) => return Err(cannot_read(e)),
    };
    match file.metadata() {
        Ok(meta) if !meta.file_type().is_file() => Err(not_regular()),
        Ok(_) => Ok(Some(file)),
        Err(e) => Err(cannot_read(e)),
    }
}

pub(crate) fn failed(detail: String) -> ToolError {
    ToolError::Failed {
        what: "queue lock".into(),
        detail,
    }
}

/// At most `MAX_TEXT + 1` bytes of `file` from its start; `None` on a read error.
pub(crate) fn read_text(file: &File) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    // The descriptor's offset is 0: it was just opened and never read or written.
    file.take(MAX_TEXT + 1)
        .read_to_end(&mut text)
        .ok()
        .map(|_| text)
}

/// The pid and since a text names, when it is a line orq wrote.
fn holder(text: &[u8]) -> Option<(u32, Timestamp)> {
    if text.len() as u64 > MAX_TEXT {
        return None;
    }
    let (b'\n', body) = text.split_last()? else {
        return None;
    };
    if body.first() != Some(&b'{')
        || body.last() != Some(&b'}')
        || body.contains(&b'\n')
        || body.contains(&b'\r')
    {
        return None;
    }
    let body = std::str::from_utf8(body).ok()?;
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(body) else {
        return None;
    };
    if object.get("v").and_then(Value::as_u64) != Some(VERSION) {
        return None;
    }
    let pid = object
        .get("pid")
        .and_then(Value::as_u64)
        .filter(|pid| (2..=2_147_483_647).contains(pid))
        .and_then(|pid| u32::try_from(pid).ok())?;
    let since = object
        .get("since")
        .and_then(Value::as_str)
        .and_then(Timestamp::parse)?;
    Some((pid, since))
}

impl QueueLock for QueueLockFile {
    fn take(&self, since: Timestamp) -> Result<QueueLockTake, ToolError> {
        let folder = &self.folder;
        if !folder.is_absolute() {
            return Err(failed(format!(
                "queue lock folder {} is not absolute",
                folder.display()
            )));
        }
        // Item 164: an import that began since the command's first look ends the take; the
        // lock is let go and its text stays as it was.
        let imported = || crate::imported_folder(folder);
        let (file, path) = open_lock(folder, "queue.lock").map_err(|e| imported().unwrap_or(e))?;
        let shown = path.display();
        let cannot_take = |e: std::io::Error| failed(format!("cannot take {shown}: {e}"));
        let taken = file.try_lock();
        if let Some(refused) = imported() {
            if taken.is_ok() {
                let _ = file.unlock();
            }
            return Err(refused);
        }
        match taken {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                // Item 143: a reader alone holds a shared lock; it is not the queue the old
                // text names.
                if file.try_lock_shared().is_ok() {
                    let _ = file.unlock();
                    return Ok(QueueLockTake::Held {
                        path,
                        pid: None,
                        since: None,
                    });
                }
                let found = read_text(&file).and_then(|t| holder(&t));
                return Ok(QueueLockTake::Held {
                    path,
                    pid: found.map(|(pid, _)| pid),
                    since: found.map(|(_, since)| since),
                });
            }
            Err(TryLockError::Error(e)) => return Err(cannot_take(e)),
        }
        let line = format!(
            "{}\n",
            json!({
                "v": VERSION,
                "pid": std::process::id(),
                "since": since.to_string(),
            })
        );
        let written = file
            .set_len(0)
            .and_then(|()| shipmaster_platform::write_all_at(&file, line.as_bytes(), 0));
        if let Err(e) = written {
            let _ = file.unlock();
            return Err(failed(format!("cannot write {shown}: {e}")));
        }
        let release = Box::new(move || {
            let _ = file.unlock();
            drop(file);
        });
        Ok(QueueLockTake::Taken(QueueLockGuard::new(&path, release)))
    }
}
