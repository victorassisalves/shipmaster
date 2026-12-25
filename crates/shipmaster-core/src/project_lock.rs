//! Item 163: one queue per project, the lock `<G>/orq/queue-project.lock` (ADR-018 decision 6).
use crate::{
    QueueLockGuard, QueueProject, Refusal, RefusalCode, Timestamp, ToolError, refusal_arg,
};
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
    /// `<file> (pid <pid>)`, or `<file>` with no pid; control characters dropped.
    pub fn text(&self) -> String {
        match self.pid {
            Some(pid) => format!("{} (pid {pid})", bare(&self.file)),
            None => bare(&self.file),
        }
    }
}

/// Every control character dropped, tab included (the frozen interface).
fn bare(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}
#[derive(Debug)]
#[non_exhaustive]
pub enum ProjectLockTake {
    Taken(QueueLockGuard),
    Other(OtherQueue),
    NoLock,
}
/// Port: the loop's takes of a project's queue lock (item 163). Never gains a required method.
pub trait ProjectQueueLock {
    fn take(
        &self,
        project: &QueueProject,
        file: &Path,
        since: Timestamp,
    ) -> Result<ProjectLockTake, ToolError>;
}
/// Port: `status`'s read of a project's queue lock (item 163). Never gains a required method.
pub trait ProjectQueueRead {
    fn other_queue(&self, common_dir: &Path, file: &Path) -> Result<Option<OtherQueue>, ToolError>;
}
/// `run --queue=<file>`'s refusal while another file's queue holds the project (choice 9).
pub fn project_in_other_queue_refusal(
    project: &str,
    file: &Path,
    other: &OtherQueue,
    lock: &Path,
) -> Refusal {
    let project = bare(project);
    let other_file = bare(other.file());
    let lock = bare(&lock.display().to_string());
    let folder = bare(&format!("{}.orq", file.display()));
    Refusal::new(
        "shipmaster",
        &format!(
            "project {project} is planned by another shipmaster queue: {}",
            other.text()
        ),
        &format!(
            "{lock} is held by the shipmaster queue of {other_file}, and one shipmaster queue plans a project at a time; this run would take its item lock and slots in {folder}"
        ),
        "run the item from that queue, or wait for it to end, or run shipmaster run without --queue",
    )
    .with_kind(RefusalCode::ProjectInOtherQueue)
    .with_arg(refusal_arg::PROJECT, &project)
    .with_arg(refusal_arg::FILE, &other_file)
    .with_arg(refusal_arg::PATH, &lock)
}
