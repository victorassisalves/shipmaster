use crate::{Areas, ItemError, ItemSource, ItemSpec, ToolError, VcsRead};

/// Port: a file as committed at the tip of a local branch (item 035).
/// Never gains a required method.
pub trait BranchFiles {
    /// The UTF-8 blob at `path`, relative to the project, on `refs/heads/<branch>`.
    fn file_at(&self, branch: &str, path: &str) -> Result<String, ToolError>;
}

/// Port: item text parsed by the same rules as `ItemSource::load` (item 035).
/// Never gains a required method.
pub trait ItemTexts {
    /// Reads text at a project-relative path; the file name supplies the item id.
    fn load_text(&self, path: &str, text: &str) -> Result<ItemSpec, ItemError>;
}

/// Areas at item 017's worktree start commit; the whole project on any failure.
pub fn start_areas(
    items: &dyn ItemSource,
    vcs: &dyn VcsRead,
    files: &dyn BranchFiles,
    texts: &dyn ItemTexts,
    item: &str,
    base: &str,
) -> Areas {
    let Ok(spec) = items.load(item) else {
        return Areas::whole();
    };
    let Ok((path, branch)) = crate::item_branch(&spec) else {
        return Areas::whole();
    };
    if vcs.current_branch().is_ok_and(|current| current == branch) {
        return spec.areas().clone();
    }
    let read = match vcs.branch_exists(&branch) {
        Ok(true) => files.file_at(&branch, path),
        Ok(false) => crate::file_at_base(files, base, path),
        Err(_) => return Areas::whole(),
    };
    let Ok(text) = read else {
        return Areas::whole();
    };
    match texts.load_text(path, &text) {
        Ok(found) => found.areas().clone(),
        Err(_) => Areas::whole(),
    }
}
