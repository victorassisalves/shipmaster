//! `shipmaster item check <project> <id>` (item 103): the ready card of one item file in the
//! project's checkout. It reads that file only: no queue file, journal or git, no lock, and
//! it writes nothing.
use shipmaster_adapter_item_files::ItemFiles;
use shipmaster_core::{
    ItemError, ItemSource, ItemSpec, ReadyCard, ReadyGap, ReadyLimits, Refusal, RefusalCode,
    refusal_arg,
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
            0 => format!(
                "shipmaster item check: item {id} has every part of the ready card in {file}"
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
    Ok(ItemCheck {
        project: folder,
        id: id.to_owned(),
        file,
        spec,
        error,
        card,
        limits,
    })
}
