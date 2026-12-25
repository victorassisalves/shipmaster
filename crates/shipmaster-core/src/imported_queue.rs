//! Item 164: a queue file that `shipmaster queue import` took over (ADR-018 decision 5).
use crate::{Refusal, RefusalCode, pending_shell_quote, refusal_arg};
use std::path::{Path, PathBuf};

/// What the marks beside a queue file say: where its import goes, when known, and whether it
/// ended. With no `to` the import is never finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedQueue {
    to: Option<PathBuf>,
    finished: bool,
}
impl ImportedQueue {
    pub fn new(to: Option<&Path>, finished: bool) -> Self {
        Self {
            to: to.map(Path::to_path_buf),
            finished,
        }
    }
    pub fn to(&self) -> Option<&Path> {
        self.to.as_deref()
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
}

/// Every control character dropped, tab included.
fn bare(path: &Path) -> String {
    path.display()
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// The refusal of every command given an imported queue file (choice 5).
pub fn queue_file_imported_refusal(file: &Path, imported: &ImportedQueue) -> Refusal {
    let shown = bare(file);
    let to = imported.to().map(bare);
    let refusal = match (&to, imported.finished()) {
        (Some(to), true) => Refusal::new(
            "shipmaster",
            &format!("queue file {shown} was imported into the installation queue"),
            &format!(
                "its entries and its state moved to {to}, and {shown} stays as it was, so a read of it would show a stopped copy and a write to it would be lost"
            ),
            "run the command again without the file, which uses the installation queue; for shipmaster run, give --queue with no value",
        ),
        _ => Refusal::new(
            "shipmaster",
            &format!("queue file {shown} is being imported into the installation queue"),
            "shipmaster queue import began on it and has not ended, so nothing may read or write its state meanwhile",
            &format!(
                "wait for that import to end; if none runs, finish it with shipmaster queue import {}",
                pending_shell_quote(&shown)
            ),
        ),
    };
    let refusal = refusal
        .with_kind(RefusalCode::QueueFileImported)
        .with_arg(refusal_arg::FILE, &shown);
    match to {
        Some(to) => refusal.with_arg(refusal_arg::IMPORTED_TO, &to),
        None => refusal,
    }
}
