//! Find a listed queue for a working directory (item 142): `status` and `pending` with no
//! file read the person's list, `<home>/.shipmaster/queues`, and use the one listed file
//! that names the project of the working directory. `shipmaster queue` writes the list.
//! Item 153: before the list, the installation queue, `<data>/queue/queue.toml` in
//! Shipmaster's data folder.
use crate::rules::Environment;
use shipmaster_adapter_item_files::{QueueFile, QueuePaths};
use shipmaster_core::{QueueSource, QueueSpec, Refusal, RefusalCode, ToolError, refusal_arg};
use shipmaster_platform::DataRule;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

/// Values supplied by the entry point for installation discovery (item 153).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeVars {
    pub shipmaster_home: Option<OsString>,
    pub home: Option<OsString>,
    pub xdg_data_home: Option<OsString>,
}

/// Item 153: Shipmaster's data folder (ADR-018 decision 2): `SHIPMASTER_HOME` as given when
/// it is set, refused when it is not an absolute path; else none on Windows (refused), none
/// with no usable home, and the platform's folder under the home folder.
pub fn data_folder(rule: DataRule, vars: &HomeVars) -> Result<Option<PathBuf>, Refusal> {
    if let Some(value) = &vars.shipmaster_home {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return Ok(Some(path));
        }
        let shown = clean(&value.to_string_lossy());
        return Err(Refusal::new(
            "shipmaster",
            &format!("SHIPMASTER_HOME is \"{shown}\", not an absolute path"),
            "shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong",
            "set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line",
        )
        .with_kind(RefusalCode::InstallationHomeInvalid)
        .with_arg(refusal_arg::PATH, &shown));
    }
    if rule == DataRule::Windows {
        return Err(Refusal::new(
            "shipmaster",
            "shipmaster has no data folder on this system",
            shipmaster_platform::UNSUPPORTED,
            "run shipmaster in WSL, or set SHIPMASTER_HOME to an absolute path; or give the queue file's path on the command line",
        )
        .with_kind(RefusalCode::InstallationHomeInvalid));
    }
    let Some(home) = home_folder(vars.home.clone()) else {
        return Ok(None);
    };
    Ok(Some(match rule {
        DataRule::MacOs => home.join("Library/Application Support/Shipmaster"),
        _ => match vars.xdg_data_home.as_ref().map(PathBuf::from) {
            Some(xdg) if xdg.is_absolute() => xdg.join("shipmaster"),
            _ => home.join(".local/share/shipmaster"),
        },
    }))
}

/// Item 153: the installation queue in `data`, `<data>/queue/queue.toml`, when it is there.
/// Each of the data folder, `queue` and the file is read without following a link (choice
/// 5): missing is no installation queue; a link, another kind or a failed read is refused.
pub fn installation_file(data: &Path) -> Result<Option<PathBuf>, Refusal> {
    // Choice 5: a last `/`, `.` parts and `//` dropped, so no link is followed through them.
    let data: PathBuf = data.components().collect();
    let queue = data.join("queue");
    let file = queue.join("queue.toml");
    for (path, folder) in [(&data, true), (&queue, true), (&file, false)] {
        let why = match fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => format!("cannot read {}: {error}", path.display()),
            Ok(meta) if meta.file_type().is_symlink() => {
                format!("{} is a symlink", path.display())
            }
            Ok(meta) if folder && !meta.is_dir() => format!("{} is not a folder", path.display()),
            Ok(meta) if !folder && !meta.is_file() => {
                format!("{} is not a regular file", path.display())
            }
            Ok(_) => continue,
        };
        return Err(Refusal::new(
            "shipmaster",
            &format!(
                "the installation queue {} cannot be used",
                clean(&file.display().to_string())
            ),
            &clean(&why),
            "fix what the Why line says, or set SHIPMASTER_HOME to another folder; or give the queue file's path on the command line",
        )
        .with_kind(RefusalCode::InstallationHomeInvalid)
        .with_arg(refusal_arg::PATH, &clean(&path.display().to_string())));
    }
    Ok(Some(file))
}

/// Item 153: the queue file a command given no file reads, and whether it is the
/// installation queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundQueue {
    pub file: PathBuf,
    pub installation: bool,
}

/// Item 153: the queue file of `command` with no file given (ADR-018 decision 4): `Ok(None)`
/// inside an agent session, before anything is read; else the installation queue when it
/// is there; else, when `list` is true, item 142's listed file (`queue_file`).
pub fn queue_for(
    command: &str,
    rule: DataRule,
    vars: &HomeVars,
    cwd: &Path,
    env: &Environment,
    list: bool,
) -> Result<Option<FoundQueue>, Refusal> {
    if env.agent_session {
        return Ok(None);
    }
    if let Some(data) = data_folder(rule, vars)?
        && let Some(file) = installation_file(&data)?
    {
        return Ok(Some(FoundQueue {
            file,
            installation: true,
        }));
    }
    if !list {
        return Ok(None);
    }
    let home = home_folder(vars.home.clone());
    Ok(
        queue_file(command, home.as_deref(), cwd, env)?.map(|file| FoundQueue {
            file,
            installation: false,
        }),
    )
}

/// The home folder: `HOME` when it is an absolute path of an existing folder; else none,
/// and there is no list.
pub fn home_folder(home: Option<OsString>) -> Option<PathBuf> {
    let home = PathBuf::from(home?);
    (home.is_absolute() && home.is_dir()).then_some(home)
}

/// The queue file `status` or `pending` (`command`) uses with no file given: `Ok(None)`
/// inside an agent session, with no home, no list or an empty one, so the entry point prints
/// its usage line; a refusal when the list cannot be read or no single file fits.
pub fn queue_file(
    command: &str,
    home: Option<&Path>,
    cwd: &Path,
    env: &Environment,
) -> Result<Option<PathBuf>, Refusal> {
    if env.agent_session {
        return Ok(None);
    }
    search(command, home, cwd, false)
}

/// Item 106: the end of each `Next:` line of `queue_file_not_listed`.
pub const GIVE_INSTALLATION: &str = "; or give shipmaster an installation queue: shipmaster queue import moves a listed queue file there, and shipmaster project add <path> adds a project to it";

/// Item 106: the queue file `shipmaster item ready` writes (choice 2): the installation
/// queue when it is there, else item 142's listed file; every refusal of the list has the
/// code `queue_file_not_listed` (choice 4). The session is checked before.
pub fn ready_queue(rule: DataRule, vars: &HomeVars, cwd: &Path) -> Result<FoundQueue, Refusal> {
    let data = data_folder(rule, vars)?;
    if let Some(data) = &data
        && let Some(file) = installation_file(data)?
    {
        return Ok(FoundQueue {
            file,
            installation: true,
        });
    }
    let home = home_folder(vars.home.clone());
    if let Some(file) = search("item ready", home.as_deref(), cwd, true)? {
        return Ok(FoundQueue {
            file,
            installation: false,
        });
    }
    let list = home.map_or("$HOME/.shipmaster/queues".to_owned(), |home| {
        clean(&QueuePaths::new(&home).file().display().to_string())
    });
    let installation = data.map_or(
        "queue/queue.toml in shipmaster's data folder".to_owned(),
        |data| {
            let data: PathBuf = data.components().collect();
            clean(&data.join("queue/queue.toml").display().to_string())
        },
    );
    Err(Refusal::new(
        "shipmaster",
        &format!("shipmaster item ready finds no installation queue and no queue file in {list}"),
        &format!("it uses the installation queue, {installation}, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither"),
        &format!("run shipmaster start <file> once with the queue file's path, which adds it to the list and starts its items, then run shipmaster item ready again from the project's folder{GIVE_INSTALLATION}"),
    )
    .with_kind(RefusalCode::QueueFileNotListed))
}

/// Item 142's search of the list; `ready` gives `item ready`'s `Next:` lines and code
/// (item 106, choice 4).
fn search(
    command: &str,
    home: Option<&Path>,
    cwd: &Path,
    ready: bool,
) -> Result<Option<PathBuf>, Refusal> {
    let refused = |what: &str, why: &str, next: String, ready_next: &str| {
        if ready {
            Refusal::new(
                "shipmaster",
                what,
                why,
                &format!("{ready_next}{GIVE_INSTALLATION}"),
            )
            .with_kind(RefusalCode::QueueFileNotListed)
        } else {
            Refusal::new("shipmaster", what, why, &next)
        }
    };
    let Some(home) = home else {
        return Ok(None);
    };
    let paths = QueuePaths::new(home);
    let list = clean(&paths.file().display().to_string());
    let lines = paths.read().map_err(|error| {
        refused(
            &format!("the list of queue files {list} cannot be read"),
            &clean(&detail(error)),
            format!("give the queue file's path: shipmaster {command} <file>; or fix the list"),
            "fix the list, then run shipmaster item ready again",
        )
    })?;
    // Item 106: for `item ready`, a list of blank and comment lines is an empty one.
    let lines: Vec<PathBuf> = if ready {
        lines
            .into_iter()
            .filter(|line| {
                let text = line.to_string_lossy();
                let text = text.trim();
                !text.is_empty() && !text.starts_with('#')
            })
            .collect()
    } else {
        lines
    };
    if lines.is_empty() {
        return Ok(None);
    }
    let cwd = fs::canonicalize(cwd).ok();
    let held = held_list(home);
    let reader = QueueFile::new();
    let mut unusable: Vec<(&Path, String)> = Vec::new();
    let mut fits: Vec<PathBuf> = Vec::new();
    for line in &lines {
        if !line.is_absolute() {
            unusable.push((line, "it is not an absolute path".into()));
            continue;
        }
        let spec = match reader.read(line) {
            Ok(spec) => spec,
            Err(refused) => {
                unusable.push((line, refused.refusal().why().to_owned()));
                continue;
            }
        };
        // Item 106: `item ready` only reads the list, so a project that holds it is no reason.
        if !ready && let Some(why) = holder(&spec, &held) {
            unusable.push((line, why));
            continue;
        }
        let fit = cwd.as_ref().is_some_and(|cwd| {
            spec.projects()
                .iter()
                .filter_map(|project| project.path())
                .any(|path| places(path).iter().any(|place| cwd.starts_with(place)))
        });
        if fit && !fits.iter().any(|file| file == spec.file()) {
            fits.push(spec.file().to_owned());
        }
    }
    let shown_cwd = clean(
        &cwd.as_deref()
            .unwrap_or(Path::new("."))
            .display()
            .to_string(),
    );
    match fits.len() {
        1 => Ok(fits.pop()),
        0 => {
            let mut why = format!(
                "it lists {}, and {} cannot be used",
                lines.len(),
                unusable.len()
            );
            if let Some((line, reason)) = unusable.first() {
                why += &format!(": {}: {reason}", clean(&line.display().to_string()));
            }
            Err(refused(
                &format!("no queue file in {list} names the project of {shown_cwd}"),
                &why,
                format!(
                    "give the queue file's path: shipmaster {command} <file>; if the list does not have it, shipmaster queue <file> adds it, and also starts its items"
                ),
                "run shipmaster item ready from the folder of a project the queue file names; if the list does not have the file, shipmaster start <file> adds it, and also starts its items",
            ))
        }
        n => {
            let shown: Vec<String> = fits
                .iter()
                .map(|file| clean(&file.display().to_string()))
                .collect();
            Err(refused(
                &format!("{n} queue files name the project of {shown_cwd}"),
                &format!("{list} holds {}", shown.join(", ")),
                format!(
                    "give the one you mean: shipmaster {command} <file>; or remove every line that leads to the old one from the list"
                ),
                "remove every line that leads to the old one from the list, then run shipmaster item ready again",
            ))
        }
    }
}

/// `shipmaster queue`'s record of its checked file (item 142): the stderr line when the file
/// cannot be added, `None` when it was added, was there already, or there is no home.
pub(crate) fn record(spec: &QueueSpec, home: Option<&Path>) -> Option<String> {
    let home = home?;
    let paths = QueuePaths::new(home);
    let why = match holder(spec, &held_list(home)) {
        Some(why) => why,
        None => match paths.add(spec.file()) {
            Ok(_) => return None,
            Err(error) => detail(error),
        },
    };
    Some(clean(&format!(
        "shipmaster queue: cannot add {} to {}: {why}; status and pending need its path",
        spec.file().display(),
        paths.file().display()
    )))
}

/// The list's path with the links of `home` resolved.
fn held_list(home: &Path) -> PathBuf {
    fs::canonicalize(home)
        .unwrap_or_else(|_| home.to_owned())
        .join(".shipmaster/queues")
}

/// The reason a file cannot be used when one of its projects holds the list.
fn holder(spec: &QueueSpec, list: &Path) -> Option<String> {
    spec.projects().iter().find_map(|project| {
        let path = project.path()?;
        places(path)
            .iter()
            .any(|place| list.starts_with(place))
            .then(|| {
                format!(
                    "the folder of project {} or its .orq folder holds the list",
                    project.name()
                )
            })
    })
}

/// A project's folders: its path, `<path>.orq`, and the folder `<path>.orq` leads to.
fn places(path: &Path) -> Vec<PathBuf> {
    let mut orq: OsString = path.as_os_str().to_owned();
    orq.push(OsStr::new(".orq"));
    let orq = PathBuf::from(orq);
    let mut places = vec![path.to_owned(), orq.clone()];
    places.extend(fs::canonicalize(&orq).ok());
    places
}

pub(crate) fn detail(error: ToolError) -> String {
    match error {
        ToolError::Failed { detail, .. }
        | ToolError::TimedOut { detail, .. }
        | ToolError::Cancelled { detail, .. } => detail,
        ToolError::Missing { program } => format!("{program} is missing"),
        ToolError::Refused(refusal) => refusal.why().to_owned(),
        other => format!("{other:?}"),
    }
}

/// The text with its control characters dropped, but tab.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}
