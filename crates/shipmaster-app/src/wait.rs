//! Item 144: `shipmaster wait`'s reads. Each reads the queue file, gathers as `status` does
//! with no slot probe, and asks whether a queue runs; it writes nothing and fetches nothing.
use crate::evidence::EvidenceFiles;
use crate::read::{gather_projects, read_queue_at};
use shipmaster_adapter_journal::{ItemLockFiles, QueueLockFile, SystemClock};
use shipmaster_core::{
    ItemLockList, QueueSpec, Refusal, StatusView, ToolError, WaitRead, WaitRequest, Waited,
    pending_shell_quote, pending_view, status_view, status_view_locks_unlisted, wait_loop,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// `shipmaster wait [<file>] <project> <id>`: follows the item until it needs someone;
/// `installation`: the installation queue, whose texts name no file (item 153).
pub fn wait(
    file: &Path,
    typed_file: bool,
    installation: bool,
    project: &str,
    item: &str,
    after_merge: bool,
    minutes: u32,
) -> Result<Waited, Refusal> {
    let request = WaitRequest {
        project,
        item,
        typed_file,
        after_merge,
        minutes,
    };
    // After the first good read, the canonical path that read gave.
    let path = RefCell::new(file.to_path_buf());
    let last: RefCell<Option<QueueSpec>> = RefCell::new(None);
    let mut read = || -> Result<WaitRead, Refusal> {
        let spec = read_queue_at(&path.borrow(), installation)?;
        *path.borrow_mut() = spec.file().to_path_buf();
        let read = read_once(&spec, project, item)?;
        *last.borrow_mut() = Some(spec);
        Ok(read)
    };
    let pr = |view: &StatusView| -> Option<u64> {
        let last = last.borrow();
        let spec = last.as_ref()?;
        let pending = pending_view(spec, view, &EvidenceFiles, Path::new("shipmaster"));
        let entry = pending.entries().iter().find(|e| {
            e.project() == project && e.item() == Some(item) && e.reason() == "merge_wait"
        })?;
        entry.pr().map(|(n, _)| n)
    };
    wait_loop(&request, &mut read, &pr, &SystemClock, &SystemClock)
}

/// One read after the queue file: the project check, the view and the queue lock's probe.
fn read_once(spec: &QueueSpec, project: &str, item: &str) -> Result<WaitRead, Refusal> {
    let file = spec.file().display().to_string();
    let quoted = |path: &Path| {
        let path = path.display().to_string();
        if spec.installation() {
            pending_shell_quote(&path)
        } else {
            path
        }
    };
    if !spec.projects().iter().any(|p| p.name() == project) {
        let names: Vec<&str> = spec.projects().iter().map(|p| p.name()).collect();
        return Err(Refusal::new(
            "shipmaster",
            &format!("project {project} is not in queue file {file}"),
            &format!(
                "shipmaster wait follows an item of a project the queue file names, and it names {}",
                names.join(", ")
            ),
            &format!("name one of its projects, or add {project} to the queue file"),
        ));
    }
    let folder: PathBuf = spec.folder();
    let view = match ItemLockFiles::new(&folder).held_items() {
        Ok(held) => {
            let mut extra: Vec<(&str, &str)> =
                held.iter().map(|(p, i)| (p.as_str(), i.as_str())).collect();
            extra.push((project, item));
            status_view(spec, &gather_projects(spec, &extra), &[], &[])
        }
        Err(e) => status_view_locks_unlisted(
            spec,
            &gather_projects(spec, &[(project, item)]),
            &[],
            &[],
            &e,
        ),
    };
    let queue_runs = QueueLockFile::new(&folder).probe().map_err(|e| {
        Refusal::new(
            "shipmaster",
            &format!("the queue lock of {file} cannot be read"),
            &detail(&e),
            &format!(
                "fix what the Why line says (shipmaster keeps its queue lock in {}), then run shipmaster wait again",
                quoted(&folder)
            ),
        )
    })?;
    Ok(WaitRead { view, queue_runs })
}

fn detail(error: &ToolError) -> String {
    match error {
        ToolError::Failed { detail, .. }
        | ToolError::TimedOut { detail, .. }
        | ToolError::Cancelled { detail, .. } => detail.clone(),
        ToolError::Missing { program } => format!("{program} is missing"),
        ToolError::Refused(refusal) => refusal.why().to_owned(),
        other => format!("{other:?}"),
    }
}
