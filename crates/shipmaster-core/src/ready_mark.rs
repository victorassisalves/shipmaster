//! Item 104: whether an item's ready card can be marked ready: the item's state, the file
//! on the base a fresh start reads, and the anchor of its pre-RED gate record.
use crate::status::tool;
use crate::{
    Areas, BaseHistory, ItemHolder, ItemLockState, ItemLockTake, ItemLocks, ProjectView, ReadyCard,
    Timestamp, ToolError,
};

/// The item-lock port of `item check`, which reads no queue file: it has no lock (L1).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoItemLocks;
impl ItemLocks for NoItemLocks {
    fn take(
        &self,
        _project: &str,
        _id: &str,
        _areas: &Areas,
        _since: Timestamp,
    ) -> Result<ItemLockTake, ToolError> {
        Err(ToolError::Failed {
            what: "item lock".into(),
            detail: "shipmaster item check takes no item lock".into(),
        })
    }
    fn probe(&self, _project: &str, _id: &str) -> Result<Option<ItemLockState>, ToolError> {
        Ok(None)
    }
    fn step(&self, _project: &str, _id: &str, _holder: &ItemHolder) -> Option<crate::RunStep> {
        None
    }
}

/// One block or note: its code and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkBlock {
    code: &'static str,
    text: String,
}
impl MarkBlock {
    fn new(code: &'static str, text: String) -> MarkBlock {
        MarkBlock { code, text }
    }
    pub fn code(&self) -> &'static str {
        self.code
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// How the checkout's item file compares with the file on the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainFile {
    Same,
    Differs,
    Missing,
}
impl MainFile {
    /// `same`, `differs` or `missing`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Differs => "differs",
            Self::Missing => "missing",
        }
    }
}

/// The item file that was read, for `ReadyMark::read`.
#[derive(Debug, Clone, Copy)]
pub struct MarkFile<'a> {
    /// The item file relative to the project.
    pub path: &'a str,
    /// The checkout's bytes of it; `None` when they cannot be read.
    pub bytes: Option<&'a [u8]>,
    /// The anchor of its `## Pre-RED gate` record.
    pub anchor: Option<&'a str>,
    /// What `file_at_base` read of it at the base.
    pub at_base: Result<&'a str, &'a ToolError>,
}

/// Whether an item's card can be marked ready (item 104).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyMark {
    base: String,
    blocks: Vec<MarkBlock>,
    notes: Vec<MarkBlock>,
    file: Option<MainFile>,
    error: Option<String>,
    anchor_on_main: Option<bool>,
    anchor_behind: Option<u32>,
}

impl ReadyMark {
    /// Judges item `id` from `view` (gathered for that id) and its card, and, when the item
    /// file was read (`file`), the file and the anchor on `base`.
    pub fn read(
        view: &ProjectView,
        id: &str,
        card: &ReadyCard,
        file: Option<MarkFile<'_>>,
        base: &str,
        history: &dyn BaseHistory,
    ) -> ReadyMark {
        let mut mark = ReadyMark {
            base: base.to_owned(),
            blocks: Vec::new(),
            notes: Vec::new(),
            file: None,
            error: None,
            anchor_on_main: None,
            anchor_behind: None,
        };
        // 1. The state.
        if let Some(problem) = view.problem() {
            mark.block(
                "state_unknown",
                format!("shipmaster cannot tell whether item {id} has started: {problem}"),
            );
        } else if let Some(item) = view.items().iter().find(|item| item.id() == id) {
            if item.merged() {
                mark.block(
                    "item_finished",
                    format!("item {id} is done: the journal has its merge"),
                );
            } else if item.closure().is_some() {
                mark.block(
                    "item_finished",
                    format!("item {id} is done: the journal has its closing"),
                );
            } else if let Some(fact) = started(item) {
                mark.block("item_started", format!("item {id} has started: {fact}"));
            }
        }
        match card.gaps().len() {
            0 => {}
            1 => mark.block("not_ready", "the card has 1 gap".into()),
            n => mark.block("not_ready", format!("the card has {n} gaps")),
        }
        let Some(file) = file else {
            return mark;
        };
        let path = file.path;
        // 2. The file on the base.
        match file.at_base {
            Ok(text) => {
                mark.file = Some(if file.bytes == Some(text.as_bytes()) {
                    MainFile::Same
                } else {
                    MainFile::Differs
                });
            }
            Err(first) => match history.has_file(base, path) {
                Ok(false) => mark.file = Some(MainFile::Missing),
                Ok(true) => mark.unread(first),
                Err(e) => mark.unread(&e),
            },
        }
        // 3. The anchor; a done item gets no `anchor_behind` note (item 154).
        let done = mark.blocks.iter().any(|b| b.code == "item_finished");
        if let Some(anchor) = file.anchor
            && mark.error.is_none()
        {
            match history.commits_after(base, anchor) {
                Ok(Some(n)) => {
                    mark.anchor_on_main = Some(true);
                    mark.anchor_behind = Some(n);
                    if n > 0 && !done {
                        let commits = if n == 1 { "commit" } else { "commits" };
                        mark.notes.push(MarkBlock::new(
                            "anchor_behind",
                            format!(
                                "{base} has {n} {commits} after the anchor {anchor} that change files outside docs/; run the pre-RED gate again if they touch this item"
                            ),
                        ));
                    }
                }
                Ok(None) => mark.anchor_on_main = Some(false),
                Err(e) => mark.unread(&e),
            }
        }
        match mark.file {
            Some(MainFile::Missing) => mark.block(
                "not_on_main",
                format!(
                    "{path} is not on {base}; pull {base} first, and if it is still not there, land it by a PR, then check again"
                ),
            ),
            Some(MainFile::Differs) => mark.block(
                "differs_from_main",
                format!(
                    "{path} differs from the file on {base}; pull {base} first, then land this file by a PR or take the file from {base}, and check again"
                ),
            ),
            _ => {}
        }
        if mark.anchor_on_main == Some(false) {
            let anchor = file.anchor.unwrap_or_default();
            mark.block(
                "anchor_not_on_main",
                format!(
                    "the anchor {anchor} is not a commit on {base}; pull {base} first, and if it is still not there, run the pre-RED gate again from {base}"
                ),
            );
        }
        mark
    }

    fn block(&mut self, code: &'static str, text: String) {
        self.blocks.push(MarkBlock::new(code, text));
    }

    /// `main_unread`, at most once; the file and the anchor stay unknown.
    fn unread(&mut self, e: &ToolError) {
        let error = tool(e);
        self.block(
            "main_unread",
            format!("{} cannot be read: {error}", self.base),
        );
        self.error = Some(error);
        self.anchor_on_main = None;
        self.anchor_behind = None;
    }

    /// The base read (`main` today).
    pub fn base(&self) -> &str {
        &self.base
    }
    /// The blocks, in their order.
    pub fn blocks(&self) -> &[MarkBlock] {
        &self.blocks
    }
    /// The notes; today only `anchor_behind`.
    pub fn notes(&self) -> &[MarkBlock] {
        &self.notes
    }
    /// No block.
    pub fn can_mark_ready(&self) -> bool {
        self.blocks.is_empty()
    }
    /// The file on the base; `None` when it cannot be read or was not looked for.
    pub fn file(&self) -> Option<MainFile> {
        self.file
    }
    /// The error line of the base's read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn anchor_on_main(&self) -> Option<bool> {
        self.anchor_on_main
    }
    pub fn anchor_behind(&self) -> Option<u32> {
        self.anchor_behind
    }
    /// `started`, `missing`, `blocked`, `uncommitted` or `ready` (choice 7).
    pub fn state(&self) -> &'static str {
        let has = |codes: &[&str]| self.blocks.iter().any(|b| codes.contains(&b.code));
        if has(&["item_finished", "item_started"]) {
            "started"
        } else if has(&["not_ready"]) {
            "missing"
        } else if has(&["state_unknown", "main_unread", "anchor_not_on_main"]) {
            "blocked"
        } else if has(&["not_on_main", "differs_from_main"]) {
            "uncommitted"
        } else {
            "ready"
        }
    }
}

/// The first fact that says the item has started (choice 3).
fn started(item: &crate::ItemStatus) -> Option<String> {
    if item.run_lock().is_some() {
        Some("a shipmaster run holds it".into())
    } else if item.run_lock_error().is_some() {
        Some("its run lock cannot be read".into())
    } else if item.item_lock().is_some_and(ItemLockState::held) {
        // Item 106: the item locks of the queue file, which `item check` does not read.
        Some("a shipmaster queue holds its item lock".into())
    } else if item.item_lock_error().is_some() {
        Some("its item lock cannot be read".into())
    } else if let Some(path) = item.worktree() {
        Some(format!("git lists its worktree {}", path.display()))
    } else if item.checked_out() {
        Some("its branch is checked out".into())
    } else if let Some(branch) = item.branches().first() {
        Some(format!("branch {branch} exists"))
    } else if !item.rows().is_empty() {
        Some("the journal has its attempts".into())
    } else {
        None
    }
}
