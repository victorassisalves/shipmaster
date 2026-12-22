//! Item 024: the queue file reader (spec-05), behind the core's `QueueSource` port.
//!
//! The location check here repeats item 020's `--notify` rule (in `shipmaster-cli`), since an
//! adapter may not depend on the command line crate.
use shipmaster_core::{
    QueueEntry, QueueLimits, QueueList, QueueProject, QueueRefused, QueueSource, QueueSpec, Refusal,
};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

/// The largest queue file orq reads, in bytes.
const MAX_BYTES: u64 = 1 << 20;
const FLAGS_WHY: &str = "the only flags are --pack and --draft, and --ci-cap=, --review-cap=, --merge-wait= or --notify= with a value";
const MERGE_WAIT_WHY: &str =
    "--merge-wait= takes one to five digits, 0 to 10080 minutes, as shipmaster run does";

/// Reads a TOML queue file. Every read reads the file again.
#[derive(Debug, Clone, Default)]
pub struct QueueFile {
    _private: (),
}
impl QueueFile {
    pub fn new() -> QueueFile {
        Self { _private: () }
    }

    /// Item 154: every check of `read` on `text` as the file `file` holds it, taken as its
    /// one hard link; a text over 1 MiB is refused as `read` refuses a larger file.
    pub fn check_text(&self, file: &Path, text: &str) -> Result<QueueSpec, QueueRefused> {
        let f = show(&file.display().to_string());
        if text.len() as u64 > MAX_BYTES {
            let why = format!("{f} would be larger than 1 MiB");
            return Err(QueueRefused::new(unreadable(&f, &why), None));
        }
        let canonical =
            fs::canonicalize(file).map_err(|e| QueueRefused::new(missing_or(&f, e), None))?;
        check(file, &f, &canonical, 1, text.as_bytes())
            .map_err(|r| QueueRefused::new(r, Some(text.as_bytes())))
    }
}
impl QueueSource for QueueFile {
    fn read(&self, file: &Path) -> Result<QueueSpec, QueueRefused> {
        let f = show(&file.display().to_string());
        let (canonical, links, bytes) =
            read_bytes(file, &f).map_err(|r| QueueRefused::new(r, None))?;
        check(file, &f, &canonical, links, &bytes).map_err(|r| QueueRefused::new(r, Some(&bytes)))
    }
}

fn show(text: &str) -> String {
    text.escape_debug().to_string()
}
fn show_path(path: &Path) -> String {
    show(&path.display().to_string())
}
fn invalid(f: &str, why: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        &format!("queue file {f} is not valid"),
        why,
        "fix the queue file and run again",
    )
    .with_kind(shipmaster_core::RefusalCode::QueueFileInvalid)
    .with_arg(shipmaster_core::refusal_arg::FILE, f)
}
fn unreadable(f: &str, why: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        &format!("queue file {f} cannot be read"),
        why,
        "give shipmaster the path of a queue file it can read",
    )
    .with_kind(shipmaster_core::RefusalCode::QueueFileUnreadable)
    .with_arg(shipmaster_core::refusal_arg::FILE, f)
}
fn io_error(f: &str, error: &std::io::Error) -> Refusal {
    unreadable(f, &format!("cannot read {f}: {error}"))
}

/// Step 1 up to the bytes: the canonical file, its link count and at most 1 MiB, all
/// from one open handle.
fn missing_or(f: &str, e: std::io::Error) -> Refusal {
    if e.kind() == ErrorKind::NotFound {
        unreadable(f, &format!("{f} does not exist"))
            .with_kind(shipmaster_core::RefusalCode::QueueFileMissing)
    } else {
        io_error(f, &e)
    }
}

fn read_bytes(file: &Path, f: &str) -> Result<(PathBuf, u64, Vec<u8>), Refusal> {
    let missing_or = |e: std::io::Error| missing_or(f, e);
    let canonical = fs::canonicalize(file).map_err(missing_or)?;
    let not_regular = || unreadable(f, &format!("{f} is not a regular file"));
    // Item 034: the path's kind before any open, so a FIFO (whose open waits for a writer),
    // or any other path that is not a regular file, is never opened.
    if !fs::metadata(&canonical).map_err(missing_or)?.is_file() {
        return Err(not_regular());
    }
    let handle = File::open(&canonical).map_err(|e| io_error(f, &e))?;
    let meta = handle.metadata().map_err(|e| io_error(f, &e))?;
    let too_large = || unreadable(f, &format!("{f} is larger than 1 MiB"));
    if !meta.is_file() {
        return Err(not_regular());
    }
    if meta.len() > MAX_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    handle
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error(f, &e))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(too_large());
    }
    let links = shipmaster_platform::link_count(&meta).map_err(|e| io_error(f, &e))?;
    Ok((canonical, links, bytes))
}

/// Everything after the bytes are read, in Behavior's order.
fn check(
    file: &Path,
    f: &str,
    canonical: &Path,
    links: u64,
    bytes: &[u8],
) -> Result<QueueSpec, Refusal> {
    if links != 1 {
        return Err(invalid(
            f,
            &format!(
                "{f} has {links} hard links; a queue file must have exactly one, since another link could be inside a project"
            ),
        ));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| invalid(f, &format!("{f} is not UTF-8 text")))?;
    let folder = canonical.parent().unwrap_or(Path::new("/")).to_owned();
    // A relative path starts at the working directory, whose own folders are no place of it.
    let base = if file.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().map_err(|e| io_error(f, &e))?
    };
    let mut places = vec![canonical.to_owned()];
    for place in component_places(&base, file) {
        places.push(place.map_err(|e| io_error(f, &e))?);
    }

    let table: toml::Table = toml::from_str(text).map_err(|e| {
        let start = e.span().map_or(0, |span| span.start);
        let line = 1 + bytes[..start.min(bytes.len())]
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        invalid(f, &format!("not TOML at line {line}: {}", e.message()))
    })?;
    let empty = toml::Table::new();
    let tables = top_level(f, &table, &empty)?;

    let projects = projects(f, &folder, tables.projects)?;
    for (i, a) in projects.iter().enumerate() {
        if let Some(b) = projects[i + 1..].iter().find(|b| b.path == a.path) {
            return Err(invalid(
                f,
                &format!(
                    "projects.{} and projects.{} name one folder, `{}`",
                    a.name,
                    b.name,
                    show_path(&a.path)
                ),
            ));
        }
    }
    let queue_projects: Vec<QueueProject> = projects
        .iter()
        .map(|p| {
            let mut project = QueueProject::new(&p.name, p.wip).with_path(&p.path);
            if p.card_gate {
                project = project.with_card_gate();
            }
            match &p.key {
                Some(key) => project.with_key(key),
                None => project,
            }
        })
        .collect();
    for (i, a) in queue_projects.iter().enumerate() {
        if let Some(b) = queue_projects[i + 1..].iter().find(|b| b.key() == a.key()) {
            return Err(invalid(
                f,
                &format!(
                    "projects.{} and projects.{} have one key, `{}`; each project needs its own, and a project with no key has its name in upper case",
                    a.name(),
                    b.name(),
                    a.key()
                ),
            ));
        }
    }
    for project in &projects {
        for d in &project.folders {
            if let Some(p) = places.iter().find(|p| p.starts_with(d)) {
                let d = show_path(d);
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("queue file {f} is inside {d}"),
                    &format!(
                        "{} is inside {d}, the folder of project {} or its .orq folder, which agent sessions of shipmaster run can write; a session could change the queue, its limits or its flags",
                        show_path(p),
                        project.name
                    ),
                    "move the queue file outside every project folder and every project's .orq folder, then run again",
                )
                .with_kind(shipmaster_core::RefusalCode::QueueFileInsideProject)
                .with_arg(shipmaster_core::refusal_arg::FILE, f));
            }
        }
    }

    let limits = limits(f, tables.limits)?;
    let flags = flags(f, tables.run, &projects)?;
    let entries = entries(f, tables.queue, &projects)?;

    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    Ok(QueueSpec::new(
        canonical,
        &entries,
        &queue_projects,
        limits,
        &flags,
    ))
}

/// For each prefix of `path` that ends in a normal component, from `path` itself up to
/// the shortest: its parent, taken from `base`, canonicalized, joined with its last
/// component. `base` gives no place of its own.
fn component_places(base: &Path, path: &Path) -> Vec<std::io::Result<PathBuf>> {
    let components: Vec<Component> = path.components().collect();
    (1..=components.len())
        .rev()
        .filter_map(|end| match components[end - 1] {
            Component::Normal(name) => {
                let parent = base.join(components[..end - 1].iter().collect::<PathBuf>());
                Some(fs::canonicalize(&parent).map(|p| p.join(name)))
            }
            _ => None,
        })
        .collect()
}

struct Tables<'a> {
    projects: &'a toml::Table,
    limits: &'a toml::Table,
    run: &'a toml::Table,
    queue: &'a toml::Table,
}

fn top_level<'a>(
    f: &str,
    table: &'a toml::Table,
    empty: &'a toml::Table,
) -> Result<Tables<'a>, Refusal> {
    const KEYS: [&str; 4] = ["projects", "limits", "run", "queue"];
    if let Some(key) = table.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(invalid(f, &format!("unknown key {}", show(key))));
    }
    let mut found = Vec::new();
    for key in KEYS {
        found.push(match table.get(key) {
            None => empty,
            Some(toml::Value::Table(t)) => t,
            Some(_) => return Err(invalid(f, &format!("{key} must be a table"))),
        });
    }
    Ok(Tables {
        projects: found[0],
        limits: found[1],
        run: found[2],
        queue: found[3],
    })
}

fn unknown_key(f: &str, table: &toml::Table, prefix: &str, keys: &[&str]) -> Result<(), Refusal> {
    match table.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(key) => Err(invalid(f, &format!("unknown key {prefix}.{}", show(key)))),
        None => Ok(()),
    }
}

/// A TOML integer within `1..=max`, or `default` when missing; compared as the `i64`.
fn bounded(
    f: &str,
    table: &toml::Table,
    key: &str,
    shown: &str,
    default: u32,
    max: i64,
) -> Result<u32, Refusal> {
    match table.get(key) {
        None => Ok(default),
        Some(toml::Value::Integer(v)) if (1..=max).contains(v) => Ok(*v as u32),
        Some(toml::Value::Integer(v)) => Err(invalid(
            f,
            &format!("{shown} is {v}; it must be from 1 to {max}"),
        )),
        Some(_) => Err(invalid(f, &format!("{shown} must be an integer"))),
    }
}

struct Project {
    name: String,
    wip: u32,
    path: PathBuf,
    /// Item 052: `card_gate = true`.
    card_gate: bool,
    /// Item 119: the configured `key`, of the form `is_key` checks.
    key: Option<String>,
    /// The folders a queue file and a `--notify` program must stay out of, in order.
    folders: Vec<PathBuf>,
}

fn with_orq(path: &Path) -> PathBuf {
    let mut text: OsString = path.as_os_str().to_owned();
    text.push(".orq");
    PathBuf::from(text)
}

fn is_name(name: &str, extra: u8) -> bool {
    let ok = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (1..=40).contains(&name.len())
        && name.as_bytes().first().is_some_and(ok)
        && name.bytes().all(|b| ok(&b) || b == extra)
}

/// Item 119: 1 to 8 of A to Z and 0 to 9, starting with a letter.
fn is_key(key: &str) -> bool {
    (1..=8).contains(&key.len())
        && key.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && key
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn projects(f: &str, folder: &Path, table: &toml::Table) -> Result<Vec<Project>, Refusal> {
    let mut projects = Vec::new();
    for (name, value) in table {
        if !is_name(name, b'-') {
            return Err(invalid(
                f,
                &format!(
                    "project name `{}` is not 1 to 40 of a to z, 0 to 9 and -, starting with a letter or digit",
                    show(name)
                ),
            ));
        }
        let toml::Value::Table(project) = value else {
            return Err(invalid(f, &format!("projects.{name} must be a table")));
        };
        unknown_key(
            f,
            project,
            &format!("projects.{name}"),
            &["path", "wip", "card_gate", "key"],
        )?;
        let written = match project.get("path") {
            None => return Err(invalid(f, &format!("projects.{name} has no path"))),
            Some(toml::Value::String(path)) if path.is_empty() => {
                return Err(invalid(f, &format!("projects.{name}.path is empty")));
            }
            Some(toml::Value::String(path)) => path,
            Some(_) => {
                return Err(invalid(
                    f,
                    &format!("projects.{name}.path must be a string"),
                ));
            }
        };
        let joined = folder.join(written);
        let path = fs::canonicalize(&joined)
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| {
                invalid(
                    f,
                    &format!(
                        "projects.{name}.path `{}` is not an existing folder",
                        show(written)
                    ),
                )
            })?;
        let wip = bounded(f, project, "wip", &format!("projects.{name}.wip"), 2, 2)?;
        let card_gate = match project.get("card_gate") {
            None => false,
            Some(toml::Value::Boolean(gate)) => *gate,
            Some(_) => {
                return Err(invalid(
                    f,
                    &format!("projects.{name}.card_gate must be a boolean"),
                ));
            }
        };
        let key = match project.get("key") {
            None => None,
            Some(toml::Value::String(key)) if is_key(key) => Some(key.clone()),
            Some(toml::Value::String(key)) => {
                return Err(invalid(
                    f,
                    &format!(
                        "projects.{name}.key `{}` is not 1 to 8 of A to Z and 0 to 9, starting with a letter",
                        show(key)
                    ),
                ));
            }
            Some(_) => {
                return Err(invalid(f, &format!("projects.{name}.key must be a string")));
            }
        };
        let dot_orq = with_orq(&path);
        let mut folders = vec![path.clone(), dot_orq.clone()];
        folders.extend(fs::canonicalize(&dot_orq).ok());
        let as_written: PathBuf = joined.components().collect();
        folders.extend(fs::canonicalize(with_orq(&as_written)).ok());
        projects.push(Project {
            name: name.clone(),
            wip,
            path,
            card_gate,
            key,
            folders,
        });
    }
    Ok(projects)
}

fn limits(f: &str, table: &toml::Table) -> Result<QueueLimits, Refusal> {
    unknown_key(f, table, "limits", &["wip", "sessions", "runners"])?;
    let wip = bounded(f, table, "wip", "limits.wip", 2, 4)?;
    let sessions = bounded(f, table, "sessions", "limits.sessions", 2, 2)?;
    let runners = bounded(f, table, "runners", "limits.runners", 1, 2)?;
    Ok(QueueLimits::new(wip, sessions, runners))
}

/// An array of strings, or empty when missing.
fn strings<'a>(table: &'a toml::Table, key: &str) -> Option<Vec<&'a str>> {
    match table.get(key) {
        None => Some(Vec::new()),
        Some(toml::Value::Array(items)) => items.iter().map(toml::Value::as_str).collect(),
        Some(_) => None,
    }
}

fn flags(f: &str, table: &toml::Table, projects: &[Project]) -> Result<Vec<String>, Refusal> {
    unknown_key(f, table, "run", &["flags"])?;
    let flags = strings(table, "flags")
        .ok_or_else(|| invalid(f, "run.flags must be an array of strings"))?;
    let mut names: Vec<&str> = Vec::new();
    for flag in &flags {
        let valued = ["--ci-cap=", "--review-cap=", "--merge-wait=", "--notify="]
            .iter()
            .any(|prefix| flag.len() > prefix.len() && flag.starts_with(prefix));
        if flag.chars().any(char::is_control)
            || !(*flag == "--pack" || *flag == "--draft" || valued)
        {
            return Err(invalid(
                f,
                &format!("run.flags has `{}`; {FLAGS_WHY}", show(flag)),
            ));
        }
        let name = flag.split('=').next().unwrap_or(flag);
        if names.contains(&name) {
            return Err(invalid(f, &format!("run.flags has {name} twice")));
        }
        names.push(name);
        if let Some(value) = flag.strip_prefix("--merge-wait=")
            && shipmaster_core::merge_wait_minutes(value).is_none()
        {
            return Err(invalid(
                f,
                &format!("run.flags has `{}`; {MERGE_WAIT_WHY}", show(flag)),
            ));
        }
        if let Some(program) = flag.strip_prefix("--notify=") {
            notify_place(f, flag, Path::new(program), projects)?;
        }
    }
    Ok(flags.iter().map(|flag| (*flag).to_owned()).collect())
}

/// An absolute `--notify` program must not be inside any listed project or its `.orq`.
fn notify_place(f: &str, flag: &str, program: &Path, projects: &[Project]) -> Result<(), Refusal> {
    if !program.is_absolute() {
        return Ok(());
    }
    let mut places: Vec<PathBuf> = fs::canonicalize(program).ok().into_iter().collect();
    places.extend(
        component_places(Path::new(""), program)
            .into_iter()
            .flatten(),
    );
    for project in projects {
        for d in &project.folders {
            if places.iter().any(|p| p.starts_with(d)) {
                return Err(invalid(
                    f,
                    &format!(
                        "run.flags has `{}`, a program inside {}, the folder of project {} or its .orq folder",
                        show(flag),
                        show_path(d),
                        project.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn entries(f: &str, table: &toml::Table, projects: &[Project]) -> Result<Vec<QueueEntry>, Refusal> {
    unknown_key(f, table, "queue", &["now", "next", "later"])?;
    let mut entries = Vec::new();
    let mut seen: BTreeMap<(String, String), &str> = BTreeMap::new();
    for (key, list) in [
        ("now", QueueList::Now),
        ("next", QueueList::Next),
        ("later", QueueList::Later),
    ] {
        let items = strings(table, key)
            .ok_or_else(|| invalid(f, &format!("queue.{key} must be an array of strings")))?;
        for e in items {
            let words: Vec<&str> = e.split_ascii_whitespace().collect();
            let [project, item] = words[..] else {
                return Err(bad_entry(f, key, e));
            };
            if !is_name(item, b'_') {
                return Err(bad_entry(f, key, e));
            }
            if !projects.iter().any(|p| p.name == project) {
                return Err(invalid(
                    f,
                    &format!(
                        "queue.{key} entry `{}` names project `{}`, which the projects table does not list",
                        show(e),
                        show(project)
                    ),
                ));
            }
            if let Some(earlier) = seen.get(&(project.to_owned(), item.to_owned())) {
                return Err(invalid(
                    f,
                    &format!(
                        "queue.{key} entry `{}` repeats `{project} {item}` of queue.{earlier}",
                        show(e)
                    ),
                ));
            }
            seen.insert((project.to_owned(), item.to_owned()), key);
            entries.push(QueueEntry::new(project, item, list));
        }
    }
    Ok(entries)
}

fn bad_entry(f: &str, key: &str, e: &str) -> Refusal {
    invalid(
        f,
        &format!(
            "queue.{key} entry `{}` is not a project name and an item id, with an item id of 1 to 40 of a to z, 0 to 9 and _, starting with a letter or digit",
            show(e)
        ),
    )
}

/// Item 154: the reader's rule for a project's name.
pub fn is_project_name(name: &str) -> bool {
    is_name(name, b'-')
}
