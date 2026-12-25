//! Item 164: RED interface stub.
use crate::Refusal;
use std::path::{Path, PathBuf};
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
pub fn queue_file_imported_refusal(_file: &Path, _imported: &ImportedQueue) -> Refusal {
    Refusal::new("shipmaster", "not built yet", "", "")
}
