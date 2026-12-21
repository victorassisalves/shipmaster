use crate::ToolError;

/// What item check reads of the local base history (item 104).
/// Never gains a required method.
pub trait BaseHistory {
    /// Whether the base tree contains a blob at the project-relative path.
    fn has_file(&self, base: &str, path: &str) -> Result<bool, ToolError>;
    /// Commits after a contained anchor that change paths outside docs/.
    fn commits_after(&self, base: &str, anchor: &str) -> Result<Option<u32>, ToolError>;
}
