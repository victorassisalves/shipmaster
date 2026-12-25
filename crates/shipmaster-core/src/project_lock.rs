//! Item 163: RED interfaces for the per-project queue lock.
use crate::{QueueLockGuard, QueueProject, Refusal, Timestamp, ToolError};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherQueue {
    file: String,
    pid: Option<u32>,
}
impl OtherQueue {
    pub fn new(file: &str, pid: Option<u32>) -> Self {
        Self {
            file: file.into(),
            pid,
        }
    }
    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
}
#[derive(Debug)]
#[non_exhaustive]
pub enum ProjectLockTake {
    Taken(QueueLockGuard),
    Other(OtherQueue),
    NoLock,
}
pub trait ProjectQueueLock {
    fn take(
        &self,
        project: &QueueProject,
        file: &Path,
        since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError>;
}
pub trait ProjectQueueRead {
    fn other_queue(&self, common_dir: &Path, file: &Path) -> Result<Option<OtherQueue>, ToolError>;
}
pub fn project_in_other_queue_refusal(
    _project: &str,
    _file: &Path,
    _other: &OtherQueue,
    _lock: &Path,
) -> Refusal {
    Refusal::new("shipmaster", "not built yet", "", "")
}
