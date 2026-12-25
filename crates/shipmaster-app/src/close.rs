//! Item 134: `shipmaster close`, the migration that records old items as delivered. A
//! person names each id; the command checks them all, reads its evidence, then appends one
//! `closed` row each to the project's journal (ADR-017, decision 2).
use crate::read::read_queue;
use crate::rules::{Environment, SessionCommand, session_refusal};
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::ItemFiles;
use shipmaster_adapter_journal::{ItemLockFiles, JournalFiles, SystemClock};
use shipmaster_adapter_shipcraft::ShipcraftCli;
use shipmaster_core::{
    CloseEvidence, ClosedAppend, ClosedRows, Refusal, ShipcraftReport, StatusPorts, VcsDirs,
    WallClock, close_changed_refusal, close_open_ids, close_rows, close_write_refusal,
    gather_project,
};
use std::path::Path;

/// `shipmaster close <file> <project> <id>... --from-report|--pr=<number>`; `pr: None` is
/// `--from-report`. The ids have the form of an item id, each given once. The text has no
/// final newline.
pub fn close(
    file: &Path,
    project: &str,
    ids: &[&str],
    pr: Option<u64>,
    env: &Environment,
) -> Result<String, Refusal> {
    if let Some(refusal) = session_refusal(SessionCommand::Close, env) {
        return Err(refusal);
    }
    let spec = read_queue(file)?;
    let Some(listed) = spec.projects().iter().find(|p| p.name() == project) else {
        let names: Vec<&str> = spec.projects().iter().map(|p| p.name()).collect();
        let f = file.display().to_string().escape_debug().to_string();
        return Err(Refusal::new(
            "shipmaster",
            &format!("project {project} is not in queue file {f}"),
            &format!(
                "shipmaster close closes items of a project the queue file names, and it names {}",
                names.join(", ")
            ),
            &format!("name one of its projects, or add {project} to the queue file"),
        ));
    };
    // One clock reading: every row of this command has the same `at`.
    let at = SystemClock.now();
    let path = listed.path().unwrap_or(Path::new(""));
    let git = GitCli::new(path);
    let items = ItemFiles::new(path);
    let journal = JournalFiles::new();
    let item_locks = ItemLockFiles::new(&spec.folder());
    let view = gather_project(
        listed,
        ids,
        &StatusPorts::new(&git, &journal, &journal, &item_locks, &items),
    );
    let open = close_open_ids(&view, ids)?;
    let mut lines: Vec<String> = Vec::new();
    let (mut closed, mut done) = (0, 0);
    let mut already = |id: &str, lines: &mut Vec<String>| {
        done += 1;
        lines.push(format!(
            "shipmaster: {project} {id} is already done; nothing written"
        ));
    };
    if open.is_empty() {
        for id in ids {
            already(id, &mut lines);
        }
        lines.push(format!("shipmaster: close: 0 closed, {done} already done"));
        return Ok(lines.join("\n"));
    }
    let evidence = match pr {
        Some(number) => CloseEvidence::Pr(number),
        None => CloseEvidence::Report(ShipcraftCli::new(path).delivery()),
    };
    let mut rows = close_rows(&view, &open, &evidence, at)?;
    // The named ids already closed go through the second read too, each with the closing
    // that counts for it: a run that writes a row of one of them meanwhile stops the
    // command, and while that closing still counts the writer writes nothing for it.
    for id in ids.iter().filter(|id| !open.contains(id)) {
        if let Some(item) = view.items().iter().find(|item| item.id() == *id)
            && let Some(closure) = item.closure()
        {
            rows.push((closure.clone(), item.rows().len()));
        }
    }
    let common_dir = git
        .common_dir()
        .map_err(|e| close_write_refusal(project, &e))?;
    // Item 164: the second look, just before the first row; `close` takes no queue lock.
    if let Some(refusal) = crate::read::imported(&spec) {
        return Err(refusal);
    }
    let written = match journal.append_closed(&common_dir, &rows) {
        Ok(ClosedAppend::Written(written)) => written,
        Ok(ClosedAppend::Changed(changed)) => {
            return Err(close_changed_refusal(project, &changed));
        }
        Err(e) => return Err(close_write_refusal(project, &e)),
    };
    for id in ids {
        let row = rows
            .iter()
            .zip(&written)
            .find(|((row, _), _)| row.item() == *id);
        match row {
            Some(((row, _), true)) => {
                closed += 1;
                lines.push(format!(
                    "shipmaster: closed {project} {id} by {} ({} {})",
                    row.by(),
                    row.source().name(),
                    row.reference()
                ));
            }
            _ => already(id, &mut lines),
        }
    }
    lines.push(format!(
        "shipmaster: close: {closed} closed, {done} already done"
    ));
    Ok(lines.join("\n"))
}
