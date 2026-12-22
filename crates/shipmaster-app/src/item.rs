//! `shipmaster item check <project> <id>` (items 103 and 104): the ready card of one item
//! file in the project's checkout, and whether it can be marked ready: the item's state as
//! `shipmaster status` reads it, the file on the base a fresh start reads, and the anchor of
//! its record. It reads no queue file and takes no lock but a shared one for one read, as
//! `status` does; it writes nothing.
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::{
    ItemFiles, MoveError, NewFileError, QueueFile, ReplaceError, move_to_now, replace_file,
};
use shipmaster_adapter_journal::{ItemLockFiles, JournalFiles, QueueEditLock, QueueLockFile};
use shipmaster_core::{
    BASE_BRANCH, ItemError, ItemLocks, ItemSource, ItemSpec, MarkBlock, MarkFile, NoItemLocks,
    QueueList, QueueProject, QueueSource, QueueSpec, ReadyCard, ReadyGap, ReadyLimits, ReadyMark,
    Refusal, RefusalCode, StatusPorts, file_at_base, gather_project, refusal_arg,
};
use std::path::{Path, PathBuf};

/// What the check read and judged.
#[derive(Debug, Clone)]
pub struct ItemCheck {
    project: PathBuf,
    id: String,
    file: String,
    spec: Option<ItemSpec>,
    error: Option<String>,
    card: ReadyCard,
    limits: ReadyLimits,
    mark: ReadyMark,
}

impl ItemCheck {
    /// The project's canonical path.
    pub fn project(&self) -> &Path {
        &self.project
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The item file relative to the project, as the reader names it.
    pub fn file(&self) -> &str {
        &self.file
    }
    /// The loaded file; `None` when it cannot be read.
    pub fn spec(&self) -> Option<&ItemSpec> {
        self.spec.as_ref()
    }
    /// Why the file cannot be read, `<path>: <detail>`.
    pub fn item_file_error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn card(&self) -> &ReadyCard {
        &self.card
    }
    pub fn limits(&self) -> ReadyLimits {
        self.limits
    }
    /// Item 104: whether the card can be marked ready.
    pub fn mark(&self) -> &ReadyMark {
        &self.mark
    }
    /// The gaps' lines of the text view, one per gap (the text of `placeholders` holds a
    /// line end).
    pub fn gap_lines(&self) -> Vec<String> {
        self.card
            .gaps()
            .iter()
            .map(|&gap| {
                let text = self.card.gap_text(gap).unwrap_or_default();
                let text = match (gap, &self.error) {
                    (ReadyGap::Unread, Some(error)) => format!("{text}: {error}"),
                    _ => text.to_owned(),
                };
                format!("{} ({}): {text}", gap.code(), gap.owner().code())
            })
            .collect()
    }
    /// The last line of the text view (choice 8).
    pub fn summary(&self) -> String {
        let (id, file) = (&self.id, &self.file);
        match self.card.gaps().len() {
            0 if self.mark.can_mark_ready() => format!(
                "shipmaster item check: item {id} has every part of the ready card in {file}, and it can be marked ready"
            ),
            0 => format!(
                "shipmaster item check: item {id} has every part of the ready card in {file}, but it cannot be marked ready"
            ),
            1 => format!("shipmaster item check: item {id} is not ready: 1 gap in {file}"),
            n => format!("shipmaster item check: item {id} is not ready: {n} gaps in {file}"),
        }
    }
}

impl std::fmt::Display for ItemCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for line in self.gap_lines() {
            writeln!(f, "{line}")?;
        }
        let line = |kind: &str, b: &MarkBlock| format!("{kind}: {}: {}", b.code(), b.text());
        for block in self
            .mark
            .blocks()
            .iter()
            .filter(|b| b.code() != "not_ready")
        {
            writeln!(f, "{}", line("blocked", block))?;
        }
        for note in self.mark.notes() {
            writeln!(f, "{}", line("note", note))?;
        }
        write!(f, "{}", self.summary())
    }
}

fn refusal(what: String, why: &str, next: &str, code: RefusalCode, path: &str) -> Refusal {
    Refusal::new("shipmaster", &what, why, next)
        .with_kind(code)
        .with_arg(refusal_arg::PATH, path)
}

/// Checks item `id` (already an item id) in the folder `project`, as typed.
pub fn check(project: &str, id: &str) -> Result<ItemCheck, Refusal> {
    let folder = std::fs::canonicalize(project)
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| {
            refusal(
                format!("project {project} is not a folder"),
                "shipmaster item check reads the item file in the project's folder",
                "give the path of the project's folder, as for shipmaster run",
                RefusalCode::ProjectNotFound,
                project,
            )
        })?;
    // Choice 5 (item 154): the folder alone, as a nameless project, and no item lock.
    let named = QueueProject::new("", 0).with_path(&folder);
    check_in(&folder, project, id, &named, &NoItemLocks)
}

/// Loads and judges the card of item `id` in `folder`, shown as `project` in a refusal,
/// then its state as the queue's project `named` with `locks` (item 106, fact 1).
fn check_in(
    folder: &Path,
    project: &str,
    id: &str,
    named: &QueueProject,
    locks: &dyn ItemLocks,
) -> Result<ItemCheck, Refusal> {
    let limits = ReadyLimits::default();
    let (file, spec, error) = match ItemFiles::new(folder).load(id) {
        Ok(spec) => (spec.path().unwrap_or_default().to_owned(), Some(spec), None),
        Err(ItemError::NotFound { .. }) => {
            return Err(refusal(
                format!("item {id} has no item file in {project}"),
                &format!(
                    "shipmaster item check reads docs/items/item-{id}-*.md in the project's folder, and there is none"
                ),
                "write that file, or give the id of an item that has one",
                RefusalCode::ItemFileMissing,
                project,
            )
            .with_arg(refusal_arg::ITEM, id));
        }
        Err(ItemError::Ambiguous { paths, .. }) => {
            let files = paths.join(", ");
            return Err(refusal(
                format!("item {id} has more than one item file in {project}: {files}"),
                "an id must name one file in docs/items",
                &format!("keep one file docs/items/item-{id}-*.md and rename or remove the others"),
                RefusalCode::ItemFileAmbiguous,
                project,
            )
            .with_arg(refusal_arg::ITEM, id)
            .with_arg(refusal_arg::FILES, &files));
        }
        Err(ItemError::Unreadable { path, detail }) => {
            let error = format!("{path}: {detail}");
            (path, None, Some(error))
        }
        // L2: a kind added later is unread, with an empty file.
        #[allow(unreachable_patterns, reason = "ItemError is non_exhaustive")]
        Err(_) => (String::new(), None, Some(String::new())),
    };
    let card = match &spec {
        Some(spec) => ReadyCard::judge(spec, limits),
        None => ReadyCard::unread(),
    };
    let mark = judge(named, locks, id, &file, spec.as_ref(), &card);
    Ok(ItemCheck {
        project: folder.to_owned(),
        id: id.to_owned(),
        file,
        spec,
        error,
        card,
        limits,
        mark,
    })
}

/// Item 104: the item's state through `gather_project`, then the file and its anchor on the
/// base a fresh start reads. Item 154: `project` as a queue file names it, and the item
/// locks to read.
fn judge(
    project: &QueueProject,
    locks: &dyn ItemLocks,
    id: &str,
    file: &str,
    spec: Option<&ItemSpec>,
    card: &ReadyCard,
) -> ReadyMark {
    let folder = project.path().unwrap_or(Path::new(""));
    let git = GitCli::new(folder);
    let items = ItemFiles::new(folder);
    let journal = JournalFiles::new();
    let view = gather_project(
        project,
        &[id],
        &StatusPorts::new(&git, &journal, &journal, locks, &items),
    );
    // Choice 4: an item file that cannot be read is not looked for on the base.
    let Some(spec) = spec else {
        return ReadyMark::read(&view, id, card, None, BASE_BRANCH, &git);
    };
    let bytes = std::fs::read(folder.join(file)).ok();
    let at_base = file_at_base(&git, BASE_BRANCH, file);
    let read = MarkFile {
        path: file,
        bytes: bytes.as_deref(),
        anchor: spec.ready_facts().gate.anchor.as_deref(),
        at_base: at_base.as_deref(),
    };
    ReadyMark::read(&view, id, card, Some(read), BASE_BRANCH, &git)
}

/// Item 105: what `shipmaster item new` wrote.
#[derive(Debug, Clone)]
pub struct ItemNew {
    project: PathBuf,
    id: String,
    file: String,
    title: String,
}

impl ItemNew {
    /// The project's canonical path.
    pub fn project(&self) -> &Path {
        &self.project
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The new file relative to the project.
    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    /// The project's path with its control characters dropped (choice 11).
    fn shown_project(&self) -> String {
        let path = self.project.display().to_string();
        path.chars().filter(|c| !c.is_control()).collect()
    }
    /// The command of the `Next:` line, each argument quoted (choice 11).
    pub fn check_command(&self) -> String {
        let project = self.shown_project();
        shipmaster_core::PendingCommand::new(&["shipmaster", "item", "check", &project, &self.id])
            .text()
    }
    /// The first line of the text view.
    pub fn summary(&self) -> String {
        format!(
            "shipmaster item new: wrote {} in {}",
            self.file,
            self.shown_project()
        )
    }
}

impl std::fmt::Display for ItemNew {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "{}", self.summary())?;
        write!(
            f,
            "Next: fill it in, then run {} to see what it still needs",
            self.check_command()
        )
    }
}

/// Item 105: whether `slug` is the slug of an item file.
pub fn is_slug(slug: &str) -> bool {
    shipmaster_core::is_item_slug(slug)
}

/// Item 105: writes the new item file of `id` (an item id) with `slug` (a slug) in the folder
/// `project`, as typed. The order of its refusals is choice 9's.
pub fn new(
    project: &str,
    id: &str,
    slug: &str,
    env: &crate::rules::Environment,
) -> Result<ItemNew, Refusal> {
    if let Some(refusal) = crate::rules::session_refusal(crate::rules::SessionCommand::ItemNew, env)
    {
        return Err(refusal);
    }
    let folder = std::fs::canonicalize(project)
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| {
            refusal(
                format!("project {project} is not a folder"),
                "shipmaster item new writes the item file in the project's folder",
                "give the path of the project's folder, as for shipmaster run",
                RefusalCode::ProjectNotFound,
                project,
            )
        })?;
    let title = shipmaster_core::item_title(slug);
    let bytes = shipmaster_core::item_template(id, &title);
    let file = format!("docs/items/item-{id}-{slug}.md");
    let failed = |reason: String| {
        refusal(
            format!("shipmaster item new cannot write {file} in {project}"),
            &reason,
            "fix what the Why line says, then run shipmaster item new again",
            RefusalCode::ItemWriteFailed,
            project,
        )
        .with_arg(refusal_arg::FILE, &file)
    };
    match ItemFiles::new(&folder).create(id, slug, bytes.as_bytes()) {
        Ok(file) => Ok(ItemNew {
            project: folder,
            id: id.to_owned(),
            file,
            title,
        }),
        Err(NewFileError::Taken(files)) => {
            let files = files.join(", ");
            Err(refusal(
                format!("item {id} already has an item file in {project}: {files}"),
                "shipmaster item new never overwrites a file, and an id must name one file in docs/items",
                "edit that file, or give an id that has no file in docs/items",
                RefusalCode::ItemIdTaken,
                project,
            )
            .with_arg(refusal_arg::ITEM, id)
            .with_arg(refusal_arg::FILES, &files))
        }
        Err(NewFileError::NotInside) => Err(failed(
            "docs/items is not a folder inside the project's folder".to_owned(),
        )),
        Err(NewFileError::CreateFolder(e)) => {
            Err(failed(format!("creating docs/items failed: {e}")))
        }
        Err(NewFileError::List(e)) => Err(failed(format!("listing docs/items failed: {e}"))),
        Err(NewFileError::CreateFile(e)) => Err(failed(format!("creating the file failed: {e}"))),
        Err(NewFileError::WriteFile(e)) => Err(failed(format!("writing the file failed: {e}"))),
    }
}

/// Item 106: what `shipmaster item ready` did.
#[derive(Debug, Clone)]
pub struct ItemReady {
    file: PathBuf,
    installation: bool,
    project: String,
    id: String,
    from: Option<QueueList>,
    position: usize,
    queue_runs: bool,
}

impl ItemReady {
    /// The queue file's canonical path.
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// `next`, `later` or `now`, where the entry was; `None` when it was in no list.
    pub fn from(&self) -> Option<&'static str> {
        self.from.map(list_name)
    }
    /// False exactly when the entry was in `now`.
    pub fn changed(&self) -> bool {
        self.from != Some(QueueList::Now)
    }
    /// The entry's place in `now`, from 1.
    pub fn position(&self) -> usize {
        self.position
    }
    /// A `shipmaster queue` held the queue lock after the write.
    pub fn queue_runs(&self) -> bool {
        self.queue_runs
    }
    fn shown(&self) -> String {
        crate::find::clean(&self.file.display().to_string())
    }
    /// The command of the `Next:` line (choices 7 and 13).
    pub fn next_command(&self) -> String {
        if self.queue_runs {
            status_command(&self.file, self.installation)
        } else {
            format!(
                "shipmaster start {}",
                shipmaster_core::pending_shell_quote(&self.shown())
            )
        }
    }
    /// The first line of the text view.
    pub fn summary(&self) -> String {
        let (entry, file, n) = (
            format!("\"{} {}\"", self.project, self.id),
            self.shown(),
            self.position,
        );
        match self.from {
            Some(QueueList::Now) => format!(
                "shipmaster item ready: {entry} is already entry {n} of now in {file}; nothing changed"
            ),
            Some(list) => format!(
                "shipmaster item ready: moved {entry} from {} to the end of now in {file}; it is entry {n} of now",
                list_name(list)
            ),
            None => format!(
                "shipmaster item ready: added {entry}, which was in no list, to the end of now in {file}; it is entry {n} of now"
            ),
        }
    }
}

impl std::fmt::Display for ItemReady {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "{}", self.summary())?;
        let file = self.shown();
        if self.queue_runs {
            write!(
                f,
                "Next: a shipmaster queue runs on {file} and reads it at its next plan, unless it plans no more (it runs with --once, or it stopped starting items); {} shows whether the entry has started",
                self.next_command()
            )
        } else {
            write!(
                f,
                "Next: no shipmaster queue runs on {file}; run {} to start it",
                self.next_command()
            )
        }
    }
}

fn list_name(list: QueueList) -> &'static str {
    match list {
        QueueList::Now => "now",
        QueueList::Next => "next",
        _ => "later",
    }
}

/// `shipmaster status`, with the file quoted but for the installation queue (choice 7).
fn status_command(file: &Path, installation: bool) -> String {
    if installation {
        "shipmaster status".to_owned()
    } else {
        let shown = crate::find::clean(&file.display().to_string());
        format!(
            "shipmaster status {}",
            shipmaster_core::pending_shell_quote(&shown)
        )
    }
}

/// Item 106 choice 16: whether `name` is a project's name by the queue reader's rule.
pub fn is_project_name(name: &str) -> bool {
    shipmaster_adapter_item_files::is_project_name(name)
}

/// Item 106: puts the entry `"<project> <id>"` (a project's name and an item id) at the end
/// of `now` in the queue the order of choice 2 finds, once the card can be marked ready.
/// The refusals come in the order of choice 9.
pub fn ready(
    project: &str,
    id: &str,
    rule: shipmaster_platform::DataRule,
    vars: &crate::find::HomeVars,
    cwd: &Path,
    env: &crate::rules::Environment,
) -> Result<ItemReady, Refusal> {
    if let Some(refusal) =
        crate::rules::session_refusal(crate::rules::SessionCommand::ItemReady, env)
    {
        return Err(refusal);
    }
    let found = crate::find::ready_queue(rule, vars, cwd)?;
    let reader = QueueFile::new();
    let spec = reader
        .read(&found.file)
        .map_err(|refused| refused.refusal().clone())?;
    let file = spec.file().to_owned();
    let shown = crate::find::clean(&file.display().to_string());
    let Some(named) = spec.projects().iter().find(|p| p.name() == project) else {
        let names: Vec<&str> = spec.projects().iter().map(QueueProject::name).collect();
        return Err(Refusal::new(
            "shipmaster",
            &format!("project {project} is not in queue file {shown}"),
            &format!(
                "shipmaster item ready moves an entry of a project the queue file names, and it names {}",
                names.join(", ")
            ),
            &format!("name one of its projects, or add [projects.{project}] to the queue file"),
        )
        .with_kind(RefusalCode::QueueProjectUnknown)
        .with_arg(refusal_arg::FILE, &shown)
        .with_arg(refusal_arg::PROJECT, project));
    };
    // Choice 8: the check, with the queue's item locks, once, before the edit lock.
    let folder = named.path().unwrap_or(Path::new("")).to_owned();
    let locks = ItemLockFiles::new(&spec.folder());
    let checked = check_in(&folder, &folder.display().to_string(), id, named, &locks)?;
    let blocks = checked.mark().blocks();
    if !blocks.is_empty() {
        let codes: Vec<&str> = blocks.iter().map(MarkBlock::code).collect();
        let texts: Vec<&str> = blocks.iter().map(MarkBlock::text).collect();
        let codes = codes.join(", ");
        let path = crate::find::clean(&folder.display().to_string());
        return Err(Refusal::new(
            "shipmaster",
            &format!("item {id} of project {project} cannot be marked ready: {codes}"),
            &texts.join("; "),
            &format!(
                "run shipmaster item check {} {id} and {} to see what blocks it, fix that, then run shipmaster item ready {project} {id} again",
                shipmaster_core::pending_shell_quote(&path),
                status_command(&file, found.installation)
            ),
        )
        .with_kind(RefusalCode::ItemNotReady)
        .with_arg(refusal_arg::FILE, &shown)
        .with_arg(refusal_arg::PROJECT, project)
        .with_arg(refusal_arg::ITEM, id)
        .with_arg(refusal_arg::BLOCKED_BY, &codes));
    }
    let failed = |reason: &str| {
        Refusal::new(
            "shipmaster",
            &format!("shipmaster item ready cannot write queue file {shown}"),
            &crate::find::clean(reason),
            "fix what the Why line says, then run shipmaster item ready again; the queue file is as it was",
        )
        .with_kind(RefusalCode::QueueWriteFailed)
        .with_arg(refusal_arg::FILE, &shown)
    };
    let in_memory = |why: &str| {
        failed(&format!(
            "the edited file failed the check in memory: {why}"
        ))
    };
    // Choice 14: the edit lock, then the file read again under it.
    let _guard = QueueEditLock::new(&spec.folder())
        .hold(EDIT_WAIT)
        .map_err(|e| failed(&format!("queue lock failed: {}", crate::find::detail(e))))?;
    let bytes = std::fs::read(&file).map_err(|e| failed(&format!("reading it failed: {e}")))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| failed("it is not UTF-8 text"))?;
    let old = reader
        .check_text(&file, text)
        .map_err(|refused| refused.refusal().clone())?;
    if !old.projects().iter().any(|p| p.name() == project) {
        return Err(failed(&format!(
            "project {project} left the file meanwhile"
        )));
    }
    let moved = match move_to_now(text, project, id) {
        Ok(moved) => moved,
        Err(MoveError::NoNow) => {
            return Err(failed(
                "it has no now list; add now = [] to its [queue] table",
            ));
        }
        Err(MoveError::Unchecked(why)) => return Err(in_memory(&why)),
    };
    if moved.from != Some(QueueList::Now) {
        let new = reader
            .check_text(&file, &moved.text)
            .map_err(|refused| in_memory(refused.refusal().why()))?;
        if entries(&new) != expected(&old, project, id) {
            return Err(in_memory("the queue reader sees another change"));
        }
        match replace_file(&file, &bytes, moved.text.as_bytes(), &mut || {}) {
            Ok(()) => {}
            Err(ReplaceError::Changed) => {
                return Err(Refusal::new(
                    "shipmaster",
                    &format!("queue file {shown} changed while shipmaster item ready wrote it"),
                    "it was read again just before the rename and its bytes differ, so a save came in between; shipmaster wrote nothing",
                    &format!("run shipmaster item ready {project} {id} again"),
                )
                .with_kind(RefusalCode::QueueFileChanged)
                .with_arg(refusal_arg::FILE, &shown));
            }
            Err(ReplaceError::Failed(why)) => return Err(failed(&why)),
        }
    }
    // Choice 13: a probe that cannot be read counts as no queue (L8).
    let queue_runs = QueueLockFile::new(&spec.folder()).probe().unwrap_or(false);
    Ok(ItemReady {
        file,
        installation: found.installation,
        project: project.to_owned(),
        id: id.to_owned(),
        from: moved.from,
        position: moved.position,
        queue_runs,
    })
}

/// Choice 14: the longest wait for another call's edit lock.
const EDIT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

type Entry = (String, String, bool);

/// The entries of `spec`, sorted, each with whether it is in `now`.
fn entries(spec: &QueueSpec) -> Vec<Entry> {
    let mut out: Vec<Entry> = spec
        .entries()
        .iter()
        .map(|e| {
            (
                e.project().to_owned(),
                e.item().to_owned(),
                e.list() == QueueList::Now,
            )
        })
        .collect();
    out.sort();
    out
}

/// The entries of `old` with `"<project> <id>"` in `now` (choice 12).
fn expected(old: &QueueSpec, project: &str, id: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = entries(old)
        .into_iter()
        .filter(|(p, i, _)| !(p == project && i == id))
        .collect();
    out.push((project.to_owned(), id.to_owned(), true));
    out.sort();
    out
}
