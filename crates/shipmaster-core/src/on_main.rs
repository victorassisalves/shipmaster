//! Item 104: what is read at the base a fresh start reads.
use crate::{BranchFiles, ToolError};

/// Port (item 104): what `shipmaster item check` reads of the history of the base a fresh
/// start reads. Never gains a required method.
pub trait BaseHistory {
    /// Whether the tree of `refs/heads/<base>` has a file (a blob) at `path`, relative to the
    /// project's top folder. `Err` when that branch or the repository cannot be read, or when
    /// `path` is not inside the project.
    fn has_file(&self, base: &str, path: &str) -> Result<bool, ToolError>;
    /// `Ok(None)` when `anchor` (7 to 64 hex digits) names no commit that `refs/heads/<base>`
    /// contains; else the number of commits of `base` after it that change a path outside
    /// `docs/`.
    fn commits_after(&self, base: &str, anchor: &str) -> Result<Option<u32>, ToolError>;
}

/// The one read of a file at the base a fresh start reads, for `start_spec`, `start_areas`
/// and `item check` (item 104). The item that builds ADR-015 changes it.
pub fn file_at_base(files: &dyn BranchFiles, base: &str, path: &str) -> Result<String, ToolError> {
    files.file_at(base, path)
}
