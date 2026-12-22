//! Item 024: queue source port and its plain values.
use crate::{QueueEntry, QueueLimits, QueueProject, Refusal};
use std::path::{Path, PathBuf};

/// A queue file, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSpec {
    file: PathBuf,
    entries: Vec<QueueEntry>,
    projects: Vec<QueueProject>,
    limits: QueueLimits,
    flags: Vec<String>,
    /// Item 153: read as the installation queue, with no file typed.
    installation: bool,
}
impl QueueSpec {
    pub fn new(
        file: &Path,
        entries: &[QueueEntry],
        projects: &[QueueProject],
        limits: QueueLimits,
        flags: &[&str],
    ) -> QueueSpec {
        Self {
            file: file.to_owned(),
            entries: entries.to_vec(),
            projects: projects.to_vec(),
            limits,
            flags: flags.iter().map(|flag| (*flag).to_owned()).collect(),
            installation: false,
        }
    }
    /// Item 153: the spec read as the installation queue: the commands its views print for
    /// `status`, `pending`, `wait` and `watch` name no file.
    pub fn at_installation(mut self) -> QueueSpec {
        self.installation = true;
        self
    }
    /// Item 153: true when the spec was read as the installation queue.
    pub fn installation(&self) -> bool {
        self.installation
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn folder(&self) -> PathBuf {
        let mut folder = self.file.as_os_str().to_owned();
        folder.push(".orq");
        PathBuf::from(folder)
    }
    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }
    pub fn projects(&self) -> &[QueueProject] {
        &self.projects
    }
    pub fn limits(&self) -> QueueLimits {
        self.limits
    }
    pub fn flags(&self) -> &[String] {
        &self.flags
    }
}

/// A refusal and the bytes read, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueRefused {
    refusal: Refusal,
    content: Option<Vec<u8>>,
}
impl QueueRefused {
    pub fn new(refusal: Refusal, content: Option<&[u8]>) -> QueueRefused {
        Self {
            refusal,
            content: content.map(<[u8]>::to_vec),
        }
    }
    pub fn refusal(&self) -> &Refusal {
        &self.refusal
    }
    pub fn content(&self) -> Option<&[u8]> {
        self.content.as_deref()
    }
}

/// Reads and checks a queue file, without writing it.
pub trait QueueSource {
    fn read(&self, file: &Path) -> Result<QueueSpec, QueueRefused>;
}
