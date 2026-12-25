//! The safety rules of `orq run`, `orq queue` and `orq answer` that do not depend on the
//! entry point (ADR-012, item 093): the `ORQ_SESSION` refusals, `--draft`, `--queue` and
//! `--notify`'s checks, the discovery card gate and the item lock of a `--queue` run.
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::ItemFiles;
use shipmaster_adapter_journal::{ItemLockFiles, ProjectQueueLockFile, SystemClock};
use shipmaster_adapter_notify::CommandNotifier;
use shipmaster_adapter_shipcraft::ShipcraftCli;
use shipmaster_core::{
    Areas, ItemLockGuard, ItemSource, QueueSpec, Refusal, VcsDirs, project_in_other_queue_refusal,
    take_item_lock_now,
};
use std::path::Path;

const BASE: &str = shipmaster_core::BASE_BRANCH;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Environment {
    /// `SHIPMASTER_SESSION` or `ORQ_SESSION` is set: the process runs inside an agent session
    /// shipmaster started.
    pub agent_session: bool,
}
impl Environment {
    /// The process environment, read once by the entry point.
    pub fn read() -> Environment {
        Environment {
            agent_session: shipmaster_adapter_agent::SESSION_MARKERS
                .iter()
                .any(|name| std::env::var_os(name).is_some()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionCommand {
    Run,
    Queue,
    Answer,
    /// Item 134: `shipmaster close`.
    Close,
    /// Item 143: `shipmaster start`.
    Start,
    /// Item 105: `shipmaster item new`.
    ItemNew,
    /// Item 154: `shipmaster item ready` (item 106).
    ItemReady,
}

/// The refusal of `command` inside an agent session (items 029, 069 and 073); `None` outside one.
pub fn session_refusal(command: SessionCommand, env: &Environment) -> Option<Refusal> {
    if !env.agent_session {
        return None;
    }
    let marker = shipmaster_adapter_agent::SESSION_MARKER;
    Some(match command {
        SessionCommand::Run => shipmaster_core::run_session_refusal(marker),
        SessionCommand::Queue => shipmaster_core::queue_session_refusal(marker),
        SessionCommand::Answer => shipmaster_core::pending_answer_session_refusal(marker),
        SessionCommand::Close => shipmaster_core::close_session_refusal(marker),
        SessionCommand::Start => shipmaster_core::start_session_refusal(marker),
        SessionCommand::ItemNew => shipmaster_core::item_new_session_refusal(marker),
        SessionCommand::ItemReady => shipmaster_core::item_ready_session_refusal(marker),
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RunRequest<'a> {
    pub project: &'a str,
    pub item: &'a str,
    pub worktree: bool,
    pub draft: bool,
    /// `--queue=<file>`.
    pub queue: Option<&'a str>,
    /// `--notify=<absolute path>`.
    pub notify: Option<&'a str>,
}

/// What a write `orq run` takes from its checks.
pub struct RunChecked {
    pub queue: Option<QueueSpec>,
    pub notifier: Option<NotifyProgram>,
    /// The item lock of a `--queue` run: its open file keeps the lock until the guard drops,
    /// and the run use case keeps it until the process exits once the run runs (items 027 and
    /// 100).
    pub item_lock: Option<ItemLockGuard>,
    /// Item 098: the queue file's name of the project, the one its item lock is taken under.
    pub(crate) queue_project: Option<String>,
}

/// The checks of a write `orq run`, in order: the agent session, `--draft`, `--queue`,
/// `--notify`, the discovery card gate, then the item lock of a `--queue` run.
pub fn run_checks(request: &RunRequest<'_>, env: &Environment) -> Result<RunChecked, Refusal> {
    let RunRequest {
        project,
        item,
        worktree,
        draft,
        queue,
        notify,
    } = *request;
    // Item 073: a write run is refused inside an agent session that orq started.
    if let Some(refusal) = session_refusal(SessionCommand::Run, env) {
        return Err(refusal);
    }
    // Item 049: `--draft` is refused without the project's opt-in, before anything else of
    // the run (item 050: with `--queue` too, before its checks).
    let shipcraft = ShipcraftCli::new(Path::new(project));
    if let Some(refusal) = draft_refusal(draft, project, &shipcraft) {
        return Err(refusal);
    }
    // Item 026: the `--queue` checks come first, then item 020's notify program, before
    // anything else of the run.
    let checked = queue.map(|file| queue_refusal(project, file)).transpose()?;
    let notifier = notify
        .map(|path| notify_refusal(project, path))
        .transpose()?;
    // Item 052: a gated project's fresh item starts only with a complete discovery card,
    // read from the file its sessions will read; checked before the item lock.
    if let Some(refusal) = checked
        .as_ref()
        .and_then(|(spec, name, _)| card_gate_refusal(spec, name, project, item, worktree))
    {
        return Err(refusal);
    }
    // Item 027: right after those checks, a `--queue` run takes its item lock.
    let item_lock = match &checked {
        Some((spec, name, canonical)) => {
            // Item 164: the second look, after the item lock and before the first slot,
            // session or branch; the lock is let go with its guard.
            let lock = item_lock(spec, name, canonical, project, item, worktree)
                .map_err(|refusal| crate::read::or_imported(spec, refusal))?;
            if let Some(refusal) = crate::read::imported(spec) {
                drop(lock);
                return Err(refusal);
            }
            Some(lock)
        }
        None => None,
    };
    let (queue, queue_project) = checked.map(|(spec, name, _)| (spec, name)).unzip();
    Ok(RunChecked {
        queue,
        notifier,
        item_lock,
        queue_project,
    })
}

/// The control characters (but tab) dropped, as the core's lines drop them.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}

/// The `Next:` line of every `--notify` refusal (items 020 and 070).
const NOTIFY_NEXT: &str = "give --notify the absolute path of an executable file outside the project and its .orq folder, or leave --notify out";

/// Item 099: a `--notify` program orq can run, as [`notify_program`] judged it. Its notifier
/// stays inside `shipmaster-app`, so an entry point holds no adapter type.
#[derive(Clone)]
pub struct NotifyProgram(pub(crate) CommandNotifier);

/// `--notify`'s program as `CommandNotifier::new` judges it, or its refusal (items 020 and
/// 070); `command` names the orq command in a `Missing` detail.
pub fn notify_program(command: &str, path: &str) -> Result<NotifyProgram, Refusal> {
    let notifier = CommandNotifier::new(Path::new(path)).map_err(|error| {
        let detail = match error {
            shipmaster_core::ToolError::Failed { detail, .. } => detail,
            shipmaster_core::ToolError::Missing { program } => {
                format!("{command} starts {program} and could not find it")
            }
            shipmaster_core::ToolError::Refused(refusal) => {
                refusal.text().lines().next().unwrap_or_default().to_owned()
            }
            _ => format!("{path} cannot be run"),
        };
        Refusal::new(
            "shipmaster",
            "--notify names no program shipmaster can run",
            &clean(&detail),
            NOTIFY_NEXT,
        )
    })?;
    Ok(NotifyProgram(notifier))
}

/// `--notify`'s notifier, or its refusals (item 020).
fn notify_refusal(project: &str, path: &str) -> Result<NotifyProgram, Refusal> {
    let notifier = notify_program("shipmaster run", path)?;
    if let Ok(canonical) = std::fs::canonicalize(project) {
        // `<project>.orq` as written and as resolved: a link there must not hide its target.
        let mut folders = vec![canonical.clone()];
        for base in [Path::new(project), canonical.as_path()] {
            let mut orq = base.as_os_str().to_owned();
            orq.push(".orq");
            let orq = std::path::PathBuf::from(orq);
            if let Ok(resolved) = std::fs::canonicalize(&orq) {
                folders.push(resolved);
            }
            folders.push(orq);
        }
        let q = notifier.0.program();
        for folder in folders {
            if q.starts_with(&folder) {
                let f = clean(&folder.display().to_string());
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("--notify names a program inside {f}"),
                    &format!(
                        "{} is inside {f}, which the agent sessions of shipmaster run can write; shipmaster would run what a session wrote, with shipmaster's rights",
                        clean(&q.display().to_string())
                    ),
                    NOTIFY_NEXT,
                ));
            }
        }
    }
    Ok(notifier)
}

/// `--queue=<file>`'s checks before the run (item 026): the queue file, the project, its path
/// and the slot folder. Returns the queue file's spec, the matched project's name (item 027)
/// and the project's canonical path.
fn queue_refusal(
    project: &str,
    file: &str,
) -> Result<(QueueSpec, String, std::path::PathBuf), Refusal> {
    let show = |path: &Path| path.display().to_string().escape_debug().to_string();
    let spec = crate::read::read_queue(Path::new(file))?;
    // Item 164: a check that refuses because the import moved the folder meanwhile gives
    // the import's refusal.
    let checked = (|| -> Result<(String, std::path::PathBuf), Refusal> {
        let f = show(spec.file());
        let shown = project.escape_debug().to_string();
        let canonical =
            std::fs::canonicalize(project).unwrap_or_else(|_| std::path::PathBuf::from(project));
        let c = show(&canonical);
        let listed = spec
            .projects()
            .iter()
            .find(|listed| listed.path() == Some(canonical.as_path()))
            .map(|listed| listed.name().to_owned());
        let Some(name) = listed else {
            return Err(Refusal::new(
                "shipmaster",
                &format!("project {shown} is not listed in queue file {f}"),
                &format!(
                    "shipmaster run --queue takes its slots for a project of the queue file, and no project in {f} has the path {c}"
                ),
                &format!(
                    "add the project to [projects] in {f}, or run shipmaster run without --queue"
                ),
            ));
        };
        if canonical.to_string_lossy().chars().any(char::is_control) {
            return Err(Refusal::new(
                "shipmaster",
                &format!("project {shown} cannot take slots"),
                &format!("its path {c} holds a control character, which a slot file cannot record"),
                "move the project to a path without control characters, or run shipmaster run without --queue",
            ));
        }
        // Item 163: another file's queue plans the project; probed before the folder is made.
        // A free lock, a text shipmaster did not write and a lock that cannot be read go on.
        if let Ok(common_dir) = GitCli::new(&canonical).common_dir() {
            let lock = ProjectQueueLockFile::new(&common_dir);
            if let Ok(Some(other)) = lock.held_by_other(spec.file())
                && other.pid().is_some()
            {
                return Err(project_in_other_queue_refusal(
                    &name,
                    spec.file(),
                    &other,
                    &lock.path(),
                ));
            }
        }
        let folder = spec.folder();
        let d = show(&folder);
        let why = {
            match shipmaster_platform::create_private_dir(&folder) {
                Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                    Some(format!("cannot create {d}: {error}"))
                }
                _ => match std::fs::symlink_metadata(&folder) {
                    Ok(meta) if meta.file_type().is_symlink() => Some(format!("{d} is a symlink")),
                    Ok(meta) if meta.is_dir() => None,
                    Ok(_) => Some(format!("{d} is not a folder")),
                    Err(error) => Some(format!("cannot read {d}: {error}")),
                },
            }
        };
        if let Some(why) = why {
            return Err(Refusal::new(
                "shipmaster",
                &format!("queue folder {d} cannot be used"),
                &why,
                &format!(
                    "make {d} a folder shipmaster can write, or run shipmaster run without --queue"
                ),
            ));
        }
        Ok((name, canonical))
    })();
    let (name, canonical) = checked.map_err(|refusal| crate::read::or_imported(&spec, refusal))?;
    Ok((spec, name, canonical))
}

/// Item 027: takes the item lock of a `--queue` run. The areas come from the item file the
/// run's sessions will read: with `--worktree`, the item's worktree `<P>.orq/item-<item>` when
/// that folder exists, else the project. An item file that cannot be loaded records `*`.
fn item_lock(
    spec: &QueueSpec,
    name: &str,
    canonical: &Path,
    project: &str,
    item: &str,
    worktree: bool,
) -> Result<ItemLockGuard, Refusal> {
    let mut folder = canonical.as_os_str().to_owned();
    folder.push(".orq");
    let kept = std::path::PathBuf::from(folder).join(format!("item-{item}"));
    let load = |dir: &Path| {
        ItemFiles::new(dir)
            .load(item)
            .map(|spec| spec.areas().clone())
            .unwrap_or_else(|_| Areas::whole())
    };
    let areas = if !worktree {
        load(Path::new(project))
    } else if kept.is_dir() {
        load(&kept)
    } else {
        // Item 035: a fresh worktree starts from the item's branch when it exists, else
        // from `BASE` (item 017): its sessions read that commit's item file.
        let files = ItemFiles::new(Path::new(project));
        let git = GitCli::new(Path::new(project));
        shipmaster_core::start_areas(&files, &git, &git, &files, item, BASE)
    };
    take_item_lock_now(
        &ItemLockFiles::new(&spec.folder()),
        &SystemClock,
        &SystemClock,
        name,
        item,
        &areas,
    )
}

/// Item 052: `orq run --queue`'s discovery card gate. `None` when the project in the queue
/// file is not gated, the start is not fresh, or the card is complete.
fn card_gate_refusal(
    spec: &QueueSpec,
    name: &str,
    project: &str,
    item: &str,
    worktree: bool,
) -> Option<Refusal> {
    let gated = spec
        .projects()
        .iter()
        .any(|listed| listed.name() == name && listed.card_gate());
    if !gated {
        return None;
    }
    let files = ItemFiles::new(Path::new(project));
    let git = GitCli::new(Path::new(project));
    let base = worktree.then_some(BASE);
    let start = shipmaster_core::start_spec(&files, &git, &git, &files, item, base)?;
    shipmaster_core::card_refusal(&start, name, spec.file())
}

/// Item 049: `--draft`'s refusal before the run, on a project whose `.shipcraft.toml` does
/// not set `[roles] green_start = "beside-red"` (item 050: `--queue` runs it too).
fn draft_refusal(draft: bool, project: &str, shipcraft: &ShipcraftCli) -> Option<Refusal> {
    if !draft {
        return None;
    }
    let p: String = project.chars().filter(|c| !c.is_control()).collect();
    let why = match shipcraft.draft_allowed() {
        Ok(true) => return None,
        Ok(false) => format!(
            "{p}/.shipcraft.toml does not set [roles] green_start = \"beside-red\", so the AGENTS.md block does not let a GREEN start beside the RED"
        ),
        Err(shipmaster_core::ToolError::Failed { detail, .. }) => clean(&detail),
        Err(other) => clean(&format!("{other:?}")),
    };
    Some(Refusal::new(
        "shipmaster",
        &format!("--draft needs Shipcraft's [roles] green_start = \"beside-red\" in {p}"),
        &why,
        "set [roles] green_start = \"beside-red\" in .shipcraft.toml on the base branch, run shipcraft init (Shipcraft 2.98.0 or later) and commit what it rewrites, or run shipmaster run again without --draft",
    ))
}
