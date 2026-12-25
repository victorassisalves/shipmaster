//! Item 163: RED stubs.
use shipmaster_core::{OtherQueue, ProjectLockTake, ProjectQueueRead, Timestamp, ToolError};
use std::path::{Path, PathBuf};
pub struct ProjectQueueLockFile;
impl ProjectQueueLockFile {
    pub fn new(_common_dir: &Path) -> Self {
        Self
    }
    pub fn path(&self) -> PathBuf {
        PathBuf::new()
    }
    pub fn held_by_other(&self, _file: &Path) -> Result<Option<OtherQueue>, ToolError> {
        Ok(None)
    }
    pub fn take(
        &self,
        _project: &str,
        _file: &Path,
        _since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError> {
        Ok(ProjectLockTake::NoLock)
    }
}
pub struct ProjectQueueFiles;
impl ProjectQueueRead for ProjectQueueFiles {
    fn other_queue(
        &self,
        _common_dir: &Path,
        _file: &Path,
    ) -> Result<Option<OtherQueue>, ToolError> {
        Ok(None)
    }
}
