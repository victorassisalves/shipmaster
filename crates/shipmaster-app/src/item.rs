//! `shipmaster item check <project> <id>` (items 103 and 104): the ready card of one item
//! file in the project's checkout, and whether it can be marked ready: the item's state as
//! `shipmaster status` reads it, the file on the base a fresh start reads, and the anchor of
//! its record. It reads no queue file and takes no lock but a shared one for one read, as
//! `status` does; it writes nothing.
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::{ItemFiles, NewFileError};
use shipmaster_adapter_journal::JournalFiles;
use shipmaster_core::{
    BASE_BRANCH, ItemError, ItemLocks, ItemSource, ItemSpec, MarkBlock, MarkFile, NoItemLocks,
    QueueProject, ReadyCard, ReadyGap, ReadyLimits, ReadyMark, Refusal, RefusalCode, StatusPorts,
    file_at_base, gather_project, refusal_arg,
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
    let limits = ReadyLimits::default();
    let (file, spec, error) = match ItemFiles::new(&folder).load(id) {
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
    // Choice 5 (item 154): the folder alone, as a nameless project, and no item lock.
    let project = QueueProject::new("", 0).with_path(&folder);
    let mark = judge(&project, &NoItemLocks, id, &file, spec.as_ref(), &card);
    Ok(ItemCheck {
        project: folder,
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
