//! Find a listed queue for a working directory (item 142): `status` and `pending` with no
//! file read the person's list, `<home>/.shipmaster/queues`, and use the one listed file
//! that names the project of the working directory. `shipmaster queue` writes the list.
use crate::rules::Environment;
use shipmaster_adapter_item_files::{QueueFile, QueuePaths};
use shipmaster_core::{QueueSource, QueueSpec, Refusal, ToolError};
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

pub fn data_folder(
    _rule: shipmaster_platform::DataRule,
    _vars: &HomeVars,
) -> Result<Option<PathBuf>, Refusal> {
    Err(Refusal::new("shipmaster", "not built yet", "", ""))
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
    let Some(home) = home else {
        return Ok(None);
    };
    let paths = QueuePaths::new(home);
    let list = clean(&paths.file().display().to_string());
    let lines = paths.read().map_err(|error| {
        Refusal::new(
            "shipmaster",
            &format!("the list of queue files {list} cannot be read"),
            &clean(&detail(error)),
            &format!("give the queue file's path: shipmaster {command} <file>; or fix the list"),
        )
    })?;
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
        if let Some(why) = holder(&spec, &held) {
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
            Err(Refusal::new(
                "shipmaster",
                &format!("no queue file in {list} names the project of {shown_cwd}"),
                &why,
                &format!(
                    "give the queue file's path: shipmaster {command} <file>; if the list does not have it, shipmaster queue <file> adds it, and also starts its items"
                ),
            ))
        }
        n => {
            let shown: Vec<String> = fits
                .iter()
                .map(|file| clean(&file.display().to_string()))
                .collect();
            Err(Refusal::new(
                "shipmaster",
                &format!("{n} queue files name the project of {shown_cwd}"),
                &format!("{list} holds {}", shown.join(", ")),
                &format!(
                    "give the one you mean: shipmaster {command} <file>; or remove every line that leads to the old one from the list"
                ),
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

fn detail(error: ToolError) -> String {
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
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}
