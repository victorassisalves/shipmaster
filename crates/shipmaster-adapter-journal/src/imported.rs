//! Item 164: the marks `shipmaster queue import` leaves beside a queue file `<file>`
//! (ADR-018 decision 5): the tombstone `<file>.orq`, a regular file of one line, and the
//! markers `<file>.orq/imported` and `<file>.orq.imported/imported`.

use serde_json::Value;
use shipmaster_core::{ImportedQueue, Timestamp, ToolError, queue_file_imported_refusal};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The longest line of a mark, its newline included.
const MAX_LINE: u64 = 4096;

/// `<file><suffix>`.
fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(file.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// Whether `file` was imported, or is being: the one place that decides (choices 1 to 4).
/// `file` is the canonical path of the queue file. Reads only; follows no link at a mark.
pub fn imported_queue(file: &Path) -> Option<ImportedQueue> {
    if let Some(to) = tombstone(file) {
        let finished = fs::symlink_metadata(&to).is_ok_and(|meta| meta.file_type().is_file());
        return Some(ImportedQueue::new(Some(&to), finished));
    }
    [
        beside(file, ".orq").join("imported"),
        beside(file, ".orq.imported").join("imported"),
    ]
    .iter()
    .find(|marker| fs::symlink_metadata(marker).is_ok())
    .map(|marker| {
        let to = regular_line(marker).and_then(|text| imported_to(&text));
        ImportedQueue::new(to.as_deref(), false)
    })
}

/// The `imported_to` of the tombstone `<file>.orq` (choice 2 (a)), when it is one.
pub(crate) fn tombstone(file: &Path) -> Option<PathBuf> {
    regular_line(&beside(file, ".orq")).and_then(|text| imported_to(&text))
}

/// The refusal of the queue file whose folder is `folder` (`<file>.orq`), when that file
/// was imported.
pub fn imported_folder(folder: &Path) -> Option<ToolError> {
    // A folder whose path is not UTF-8 is read lossily: no mark is found beside it (L6).
    let file = PathBuf::from(folder.to_string_lossy().strip_suffix(".orq")?);
    imported_queue(&file)
        .map(|imported| ToolError::Refused(queue_file_imported_refusal(&file, &imported)))
}

/// At most `MAX_LINE + 1` bytes of the regular file at `path`, no link followed.
fn regular_line(path: &Path) -> Option<Vec<u8>> {
    if !fs::symlink_metadata(path).ok()?.file_type().is_file() {
        return None;
    }
    let file = shipmaster_platform::open(
        std::fs::OpenOptions::new().read(true),
        path,
        crate::NO_FOLLOW_NO_WAIT,
    )
    .ok()?;
    if !file.metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut text = Vec::new();
    File::take(file, MAX_LINE + 1).read_to_end(&mut text).ok()?;
    Some(text)
}

/// The `imported_to` of a mark's line (choice 1), when the text is one.
fn imported_to(text: &[u8]) -> Option<PathBuf> {
    if text.len() as u64 > MAX_LINE {
        return None;
    }
    let (b'\n', body) = text.split_last()? else {
        return None;
    };
    if body.contains(&b'\n') {
        return None;
    }
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(body) else {
        return None;
    };
    if object.get("v").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    object
        .get("at")
        .and_then(Value::as_str)
        .and_then(Timestamp::parse)?;
    object
        .get("imported_to")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .filter(|to| to.is_absolute())
}
