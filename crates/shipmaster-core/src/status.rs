//! Item 028: read-only queue status ports and view.
use crate::*;
use std::fmt;
use std::path::{Path, PathBuf};
pub const STATUS_SCHEMA: &str = "shipmaster-status";
pub const STATUS_VERSION: u32 = 1;
pub trait RunLockProbe {
    fn probe_run_lock(&self, git_dir: &Path) -> Result<Option<RunHolder>, ToolError>;
}
pub trait ItemBranches {
    fn item_branches(&self) -> Result<Vec<String>, ToolError>;
}
pub trait ProjectGit: VcsRead + Worktrees + VcsDirs + ItemBranches {}
impl<T: VcsRead + Worktrees + VcsDirs + ItemBranches> ProjectGit for T {}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotState {
    state: &'static str,
    pid: Option<u32>,
    alive: Option<&'static str>,
    session_dir: Option<String>,
    detail: Option<String>,
    path: Option<PathBuf>,
}
impl SlotState {
    pub fn free() -> Self {
        Self {
            state: "free",
            pid: None,
            alive: None,
            session_dir: None,
            detail: None,
            path: None,
        }
    }
    pub fn held(pid: Option<u32>) -> Self {
        Self {
            state: "held",
            pid,
            ..Self::free()
        }
    }
    pub fn orphan_group(pid: u32) -> Self {
        Self {
            state: "orphan",
            pid: Some(pid),
            alive: Some("group"),
            ..Self::free()
        }
    }
    pub fn orphan_session(pid: u32) -> Self {
        Self {
            state: "orphan",
            pid: Some(pid),
            alive: Some("session"),
            ..Self::free()
        }
    }
    pub fn unjudged(detail: &str) -> Self {
        Self {
            state: "unjudged",
            detail: Some(detail.into()),
            ..Self::free()
        }
    }
    pub fn with_session_dir(mut self, dir: &str) -> Self {
        self.session_dir = Some(dir.into());
        self
    }
    pub fn with_path(mut self, path: &Path) -> Self {
        self.path = Some(path.into());
        self
    }
    pub fn name(&self) -> &'static str {
        self.state
    }
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
    pub fn alive(&self) -> Option<&'static str> {
        self.alive
    }
    pub fn session_dir(&self) -> Option<&str> {
        self.session_dir.as_deref()
    }
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}
pub trait SlotProbe {
    fn probe_slot(&self, kind: SlotKind, index: u32) -> SlotState;
}

/// Item 027 choice 11: the recorded areas that count, or `None` (the whole project).
pub fn held_areas(
    item_lock: Option<&ItemLockState>,
    run_lock: bool,
    rows: &[JournalRow],
) -> Option<Areas> {
    let state = item_lock?;
    let holder = state.holder()?;
    if state.held() {
        return Some(holder.areas().clone());
    }
    if run_lock {
        return None;
    }
    let last_start = rows.iter().rev().find_map(|row| match row {
        JournalRow::Start(start) if start.key().item() == holder.id() => Some(start.at()),
        JournalRow::Start(_) | JournalRow::End(_) => None,
    })?;
    (last_start >= holder.since()).then(|| holder.areas().clone())
}

/// Item 028 choice 5: `plan_queue`, with an overall limit of 0 while `unread` is true.
/// `orq status` and `orq queue` (item 030) both call it.
pub fn plan_queue_failing_closed(
    entries: &[QueueEntry],
    projects: &[QueueProject],
    facts: &[ProjectFacts],
    limits: &QueueLimits,
    started_here: &[StartedHere],
    unread: bool,
) -> QueuePlan {
    if unread {
        let closed = QueueLimits::new(0, limits.sessions(), limits.runners());
        plan_queue(entries, projects, facts, &closed, started_here)
    } else {
        plan_queue(entries, projects, facts, limits, started_here)
    }
}

/// The ports `gather_project` reads (item 028). `new` never gains an argument; a later port
/// comes as an optional `with_<port>(self, &'a dyn <Port>) -> Self` builder, and later data
/// as an optional `with_<data>(self, &'a <data>) -> Self` builder (item 069's `with_answers`).
pub struct StatusPorts<'a> {
    git: &'a dyn ProjectGit,
    journal: &'a dyn JournalReader,
    run_locks: &'a dyn RunLockProbe,
    item_locks: &'a dyn ItemLocks,
    items: &'a dyn ItemSource,
    base_read: Option<&'a dyn crate::BaseRead>,
    /// Item 069: the queue file's answers, in file order.
    answers: Option<&'a [PendingAnswer]>,
    /// Item 163: the project's queue lock, read for the queue file given.
    queue_read: Option<(&'a dyn crate::ProjectQueueRead, &'a Path)>,
}
impl<'a> StatusPorts<'a> {
    pub fn new(
        git: &'a dyn ProjectGit,
        journal: &'a dyn JournalReader,
        run_locks: &'a dyn RunLockProbe,
        item_locks: &'a dyn ItemLocks,
        items: &'a dyn ItemSource,
    ) -> Self {
        Self {
            git,
            journal,
            run_locks,
            item_locks,
            items,
            base_read: None,
            answers: None,
            queue_read: None,
        }
    }
    /// Item 163: reads each project's queue lock for `file`, the queue file's canonical path.
    pub fn with_queue_read(
        mut self,
        read: &'a dyn crate::ProjectQueueRead,
        file: &'a Path,
    ) -> Self {
        self.queue_read = Some((read, file));
        self
    }
    pub fn with_base_read(mut self, read: &'a dyn crate::BaseRead) -> Self {
        self.base_read = Some(read);
        self
    }
}

/// One item of a project as the view sees it (item 028).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStatus {
    id: String,
    areas: Areas,
    item_file_error: Option<String>,
    worktree: Option<PathBuf>,
    /// Item 151: git lists its worktree as prunable, or its folder is gone (a locked record
    /// whose folder is gone is not prunable).
    worktree_prunable: bool,
    old_layout: bool,
    /// Item 134: one of its `item/<id>-` branches is checked out in a worktree git lists,
    /// wherever that worktree is.
    checked_out: bool,
    branches: Vec<String>,
    item_lock: Option<ItemLockState>,
    item_lock_error: Option<String>,
    run_lock: Option<RunHolder>,
    run_lock_error: Option<String>,
    held_areas: Option<Areas>,
    rows: Vec<JournalRow>,
    card: DiscoveryCard,
    /// Item 103: the ready card of the checkout's file, judged with the core's limits.
    ready: ReadyCard,
    /// Item 103: the card's `- Source:` bullet.
    source: Option<CardSource>,
    /// Whether its project is gated: only then does `facts` pass the card (item 052).
    card_gate: bool,
    /// Item 065: the journal's merge of this item follows every other non-draft row of it.
    merged: bool,
    /// Item 133: the closing that counts, when no merge does.
    closure: Option<ClosedRow>,
    /// Item 069: the answer that holds for this item.
    answer: Option<PendingAnswer>,
    /// Item 098: the loaded item file's title.
    title: Option<String>,
    /// Item 098: the step its held item lock's holder recorded.
    step: Option<crate::RunStep>,
    /// Item 135: the journal knows it (a non-draft attempt row, a merge or a closing).
    journal: bool,
}
impl ItemStatus {
    /// Item 151: its worktree exists, its folder is there and git does not list it as prunable.
    pub(crate) fn worktree_usable(&self) -> bool {
        self.worktree.is_some() && !self.worktree_prunable
    }
    pub fn merged(&self) -> bool {
        self.merged
    }
    /// Item 133: the closing that counts, when no merge counts.
    pub fn closure(&self) -> Option<&ClosedRow> {
        self.closure.as_ref()
    }

    /// Item 098: `ItemSpec::title()` of the item file the view loaded; `None` when it was
    /// not loaded.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
    /// Item 098: the step its held item lock's holder recorded; `None` otherwise.
    pub fn step(&self) -> Option<crate::RunStep> {
        self.step
    }
    /// Only the id; every other fact empty.
    fn bare(id: &str) -> Self {
        Self {
            id: id.into(),
            areas: Areas::whole(),
            item_file_error: None,
            worktree: None,
            worktree_prunable: false,
            old_layout: false,
            checked_out: false,
            branches: Vec::new(),
            item_lock: None,
            item_lock_error: None,
            run_lock: None,
            run_lock_error: None,
            held_areas: None,
            rows: Vec::new(),
            card: DiscoveryCard::unread(),
            ready: ReadyCard::unread(),
            source: None,
            card_gate: false,
            merged: false,
            closure: None,
            answer: None,
            title: None,
            step: None,
            journal: false,
        }
    }
    /// The item file's card; `DiscoveryCard::unread()` when the file cannot be loaded.
    pub fn card(&self) -> &DiscoveryCard {
        &self.card
    }
    /// Item 103: the ready card; `ReadyCard::unread()` when the file cannot be loaded.
    pub fn ready(&self) -> &ReadyCard {
        &self.ready
    }
    /// Item 103: the card's source, if the file was loaded and has one.
    pub fn source(&self) -> Option<&CardSource> {
        self.source.as_ref()
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn areas(&self) -> &Areas {
        &self.areas
    }
    pub fn item_file_error(&self) -> Option<&str> {
        self.item_file_error.as_deref()
    }
    pub fn worktree(&self) -> Option<&Path> {
        self.worktree.as_deref()
    }
    pub fn old_layout(&self) -> bool {
        self.old_layout
    }
    /// Item 134: one of its item branches is checked out in a worktree git lists, the
    /// project checkout included.
    pub fn checked_out(&self) -> bool {
        self.checked_out
    }
    pub fn branches(&self) -> &[String] {
        &self.branches
    }
    pub fn item_lock(&self) -> Option<&ItemLockState> {
        self.item_lock.as_ref()
    }
    pub fn item_lock_error(&self) -> Option<&str> {
        self.item_lock_error.as_deref()
    }
    pub fn run_lock(&self) -> Option<&RunHolder> {
        self.run_lock.as_ref()
    }
    pub fn run_lock_error(&self) -> Option<&str> {
        self.run_lock_error.as_deref()
    }
    pub fn held_areas(&self) -> Option<&Areas> {
        self.held_areas.as_ref()
    }
    pub fn rows(&self) -> &[JournalRow] {
        &self.rows
    }
    /// Whether its item lock is held or cannot be read.
    fn item_lock_counts(&self) -> bool {
        self.item_lock.as_ref().is_some_and(ItemLockState::held) || self.item_lock_error.is_some()
    }
    pub fn facts(&self) -> ItemFacts {
        let mut facts = ItemFacts::new(&self.id)
            .with_areas(self.areas.clone())
            .with_rows(&self.rows);
        if self.card_gate {
            facts = facts.with_card(self.card.clone());
        }
        if self.worktree.is_some() {
            facts = facts.with_worktree();
        }
        if self.old_layout {
            facts = facts.with_old_layout();
        }
        if !self.branches.is_empty() {
            facts = facts.with_branch();
        }
        if self.item_lock_counts() {
            facts = facts.with_item_lock();
        }
        if self.run_lock.is_some() || self.run_lock_error.is_some() {
            facts = facts.with_run_lock();
        }
        if let Some(areas) = &self.held_areas {
            facts = facts.with_recorded_areas(areas.clone());
        }
        if self.merged || self.closure.is_some() {
            facts = facts.with_merged();
        }
        if let Some(answer) = &self.answer {
            match answer.choice() {
                PendingChoice::Retry => facts = facts.with_retry(answer.at()),
                // Item 146: a verdict that holds.
                choice if choice.is_verdict() => facts = facts.with_verdict(answer.at()),
                _ => {}
            }
        }
        facts
    }
}

/// One project as the view sees it (item 028).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectView {
    name: String,
    path: PathBuf,
    wip: u32,
    problem: Option<String>,
    items: Vec<ItemStatus>,
    /// The branch of `git worktree list`'s first record.
    main_branch: Option<String>,
    base_state: Option<crate::BaseState>,
    base_error: Option<String>,
    card_gate: bool,
    /// A project the queue file does not name, gathered from its held item locks (item 064).
    unlisted: bool,
    key: String,
    /// Item 163: another queue file's queue plans it.
    other_queue: Option<crate::OtherQueue>,
}
impl ProjectView {
    /// Item 119: the project's `QueueProject::key()`; for a project the queue file does
    /// not name, its name in upper case.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The project's `QueueProject::card_gate()`.
    pub fn card_gate(&self) -> bool {
        self.card_gate
    }
    pub fn base_state(&self) -> Option<crate::BaseState> {
        self.base_state
    }
    pub fn base_error(&self) -> Option<&str> {
        self.base_error.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// The project's work-in-progress limit, `QueueProject::wip()`.
    pub fn wip(&self) -> u32 {
        self.wip
    }
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
    /// Sorted by id. With a problem: only the ids given, each with its item-lock probe.
    pub fn items(&self) -> &[ItemStatus] {
        &self.items
    }
    /// `None` with a problem. A base that is behind, or that cannot be read, makes the
    /// project's base stale (item 031).
    pub fn facts(&self) -> Option<ProjectFacts> {
        if self.problem.is_some() {
            return None;
        }
        let facts = self
            .items
            .iter()
            .fold(ProjectFacts::new(&self.name), |facts, item| {
                facts.with_item(item.facts())
            });
        let facts = match &self.other_queue {
            Some(other) => facts.with_other_queue(other.clone()),
            None => facts,
        };
        if self.base_stale() {
            Some(facts.with_stale_base())
        } else {
            Some(facts)
        }
    }
    fn base_stale(&self) -> bool {
        matches!(self.base_state, Some(crate::BaseState::Behind(_))) || self.base_error.is_some()
    }
    /// The base was compared with a fetched `origin/main`, or its read failed (item 031).
    fn base_checked(&self) -> bool {
        matches!(
            self.base_state,
            Some(crate::BaseState::Current | crate::BaseState::Behind(_))
        ) || self.base_error.is_some()
    }
    fn item(&self, id: &str) -> Option<&ItemStatus> {
        self.items.iter().find(|item| item.id == id)
    }
}

/// A tool error as one line (item 028, "`gather_project`").
pub(crate) fn tool(e: &ToolError) -> String {
    match e {
        ToolError::Failed { what, detail }
        | ToolError::TimedOut { what, detail }
        | ToolError::Cancelled { what, detail } => {
            format!("{what} failed: {detail}")
        }
        ToolError::Missing { program } => format!("{program} is not installed or not on PATH"),
        ToolError::Refused(refusal) => refusal.what().to_string(),
    }
}

/// An item id: 1 to 40 of `a` to `z`, `0` to `9` and `_`, first a letter or a digit.
fn is_item_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=40).contains(&bytes.len())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
        && bytes[0] != b'_'
}

/// The item id of a branch `item/<id>-...`, when it is one.
fn branch_item(branch: &str) -> Option<&str> {
    let rest = branch.strip_prefix("item/")?;
    let (id, _) = rest.split_once('-')?;
    is_item_id(id).then_some(id)
}

fn item_file_error(id: &str, e: &ItemError) -> String {
    match e {
        ItemError::NotFound { .. } => format!("no item file docs/items/item-{id}-*.md"),
        ItemError::Ambiguous { paths, .. } => format!("several item files: {}", paths.join(", ")),
        ItemError::Unreadable { path, detail } => format!("{path}: {detail}"),
    }
}

/// Item lock of one id, into `item`: its state or error and, for a held lock with a holder,
/// the step that holder recorded (item 098).
fn probe_lock(item: &mut ItemStatus, locks: &dyn ItemLocks, project: &str) {
    match locks.probe(project, &item.id) {
        Ok(state) => {
            item.step = state
                .as_ref()
                .filter(|state| state.held())
                .and_then(ItemLockState::holder)
                .and_then(|holder| locks.step(project, &item.id, holder));
            item.item_lock = state;
        }
        Err(e) => item.item_lock_error = Some(tool(&e)),
    }
}

/// What steps 2 to 11 read for a project with no problem.
struct Read {
    items: Vec<ItemStatus>,
    main_branch: Option<String>,
    other_queue: Option<crate::OtherQueue>,
}

/// Steps 1 to 11; `Err` is the project's problem.
fn read_project(
    project: &QueueProject,
    ids: &[&str],
    ports: &StatusPorts<'_>,
) -> Result<Read, String> {
    let name = project.name();
    let git = ports.git;
    // 1.
    if project.path().is_none() {
        return Err(format!("the queue file gives no path for project {name}"));
    }
    // 2.
    let root = git.root().map_err(|e| tool(&e))?;
    // 3.
    let records = git.list().map_err(|e| tool(&e))?;
    let Some(first) = records.first() else {
        return Err("git worktree list listed no worktree".into());
    };
    if first.path() != root {
        return Err(format!(
            "{} is a linked worktree of {}; list the main checkout in the queue file",
            root.display(),
            first.path().display()
        ));
    }
    // 4.
    let branches = git.item_branches().map_err(|e| tool(&e))?;
    // 5.
    let git_dir = git.git_dir().map_err(|e| tool(&e))?;
    let common_dir = git.common_dir().map_err(|e| tool(&e))?;
    // 5a. Item 163: the project's queue lock.
    let other_queue = match ports.queue_read {
        Some((read, file)) => read
            .other_queue(&common_dir, file)
            .map_err(|e| format!("its queue lock cannot be read: {}", tool(&e)))?,
        None => None,
    };
    // 6.
    let journal = match ports.journal.read(&common_dir) {
        Ok(None) => JournalRead::new("", Vec::new(), Vec::new()),
        Ok(Some(read)) if read.skipped().is_empty() => read,
        Ok(Some(read)) => {
            let lines: Vec<String> = read.skipped().iter().map(u64::to_string).collect();
            return Err(format!(
                "the attempt journal {} has lines shipmaster cannot read: {}; once no shipmaster run is going, \
                 a person fixes or removes those lines",
                read.path(),
                lines.join(", ")
            ));
        }
        Err(e) => {
            let detail = match &e {
                ToolError::Failed { detail, .. } => detail.clone(),
                other => tool(other),
            };
            return Err(format!("the attempt journal cannot be read: {detail}"));
        }
    };
    // 8.
    let main_branch = first.branch().map(str::to_string);
    let old_layout = first.branch().and_then(branch_item).map(str::to_string);
    // 7.
    let main_lock = match ports.run_locks.probe_run_lock(&git_dir) {
        Err(e) => return Err(tool(&e)),
        Ok(None) => None,
        Ok(Some(holder)) => match holder.item().filter(|item| is_item_id(item)) {
            Some(item) => Some((item.to_string(), holder)),
            None => match &old_layout {
                Some(id) => Some((id.clone(), holder)),
                None => {
                    return Err(format!(
                        "a run holds {} and its holder line is not one shipmaster can read",
                        holder.path()
                    ));
                }
            },
        },
    };
    // 9.
    let main_path = first.path();
    let orq_dir = match (main_path.parent(), main_path.file_name()) {
        (Some(parent), Some(file)) => {
            let mut folder = file.to_os_string();
            folder.push(".orq");
            Some(crate::paths::join(parent, folder))
        }
        _ => None,
    };
    // Item 060: a record is an item worktree when its path is the folder orq builds for its
    // last part, or resolves to what that folder resolves to; the item's worktree is the built one.
    let mut worktrees: Vec<(String, &WorktreeEntry, PathBuf)> = Vec::new();
    for record in records.iter().skip(1) {
        let Some(orq_dir) = orq_dir.as_deref() else {
            break;
        };
        let path = record.path();
        let Some(file) = path.file_name() else {
            continue;
        };
        let Some(id) = file
            .to_str()
            .and_then(|file| file.strip_prefix("item-"))
            .filter(|id| is_item_id(id))
        else {
            continue;
        };
        let built = crate::paths::join(orq_dir, file);
        if path != built && git.resolve(path) != git.resolve(&built) {
            continue;
        }
        if !worktrees.iter().any(|(known, _, _)| known == id) {
            worktrees.push((id.to_string(), record, built));
        }
    }
    // Item 135: the journal's items, with the form of an item id.
    let known: std::collections::BTreeSet<&str> = journal
        .rows()
        .iter()
        .map(JournalRow::key)
        .filter(|key| key.phase() != Phase::Draft)
        .map(AttemptKey::item)
        .chain(journal.merges().iter().map(|(_, merge)| merge.item()))
        .chain(journal.closures().iter().map(|(_, closed)| closed.item()))
        .filter(|id| is_item_id(id))
        .collect();
    // 10.
    let mut all: Vec<String> = ids.iter().map(|id| (*id).to_string()).collect();
    all.extend(known.iter().map(|id| (*id).to_string()));
    all.extend(worktrees.iter().map(|(id, _, _)| id.clone()));
    all.extend(old_layout.iter().cloned());
    all.extend(main_lock.iter().map(|(id, _)| id.clone()));
    all.sort();
    all.dedup();
    // 11.
    let items = all
        .iter()
        .map(|id| {
            let mut item = ItemStatus::bare(id);
            item.journal = known.contains(id.as_str());
            probe_lock(&mut item, ports.item_locks, name);
            let found = worktrees.iter().find(|(known, _, _)| known == id);
            let record = found.map(|(_, record, _)| *record);
            if let Some(record) = record
                && !record.prunable()
                && !item.item_lock_counts()
            {
                match git.worktree_git_dir(record.path()) {
                    Ok(dir) => match ports.run_locks.probe_run_lock(&dir) {
                        Ok(holder) => item.run_lock = holder,
                        Err(e) => item.run_lock_error = Some(tool(&e)),
                    },
                    Err(e) => item.run_lock_error = Some(tool(&e)),
                }
            }
            match ports.items.load(id) {
                Ok(spec) => {
                    item.areas = spec.areas().clone();
                    item.card = spec.card().clone();
                    item.ready = ReadyCard::judge(&spec, ReadyLimits::default());
                    item.source = spec.ready_facts().source.clone();
                    item.title = Some(spec.title().to_owned());
                }
                Err(e) => item.item_file_error = Some(item_file_error(id, &e)),
            }
            item.worktree = found.map(|(_, _, built)| built.clone());
            item.worktree_prunable =
                record.is_some_and(|record| record.prunable() || !git.present(record.path()));
            item.old_layout = old_layout.as_deref() == Some(id.as_str());
            item.checked_out = records
                .iter()
                .any(|record| record.branch().and_then(branch_item) == Some(id.as_str()));
            let prefix = format!("item/{id}-");
            item.branches = branches
                .iter()
                .filter(|branch| branch.starts_with(&prefix))
                .cloned()
                .collect();
            if item.run_lock.is_none()
                && let Some((_, holder)) = main_lock.as_ref().filter(|(known, _)| known == id)
            {
                item.run_lock = Some(holder.clone());
            }
            // Item 050: a draft's rows are never the item's state.
            item.rows = journal
                .rows()
                .iter()
                .filter(|row| row.key().item() == id && row.key().phase() != Phase::Draft)
                .cloned()
                .collect();
            // Items 065 and 133: a merge or a closing counts while no non-draft row of the
            // item follows it.
            match journal.delivered(id) {
                Some(Delivered::Merged(_)) => item.merged = true,
                Some(Delivered::Closed(closed)) => item.closure = Some(closed.clone()),
                None => {}
            }
            item.held_areas = if item.item_lock_error.is_some() || item.run_lock_error.is_some() {
                None
            } else {
                held_areas(item.item_lock.as_ref(), item.run_lock.is_some(), &item.rows)
            };
            item
        })
        .collect();
    Ok(Read {
        items,
        main_branch,
        other_queue,
    })
}

/// Reads one project's facts without writing (item 028).
pub fn gather_project(
    project: &QueueProject,
    ids: &[&str],
    ports: &StatusPorts<'_>,
) -> ProjectView {
    let mut view = ProjectView {
        name: project.name().into(),
        path: project.path().unwrap_or(Path::new("")).into(),
        wip: project.wip(),
        problem: None,
        items: Vec::new(),
        main_branch: None,
        base_state: None,
        base_error: None,
        card_gate: project.card_gate(),
        unlisted: false,
        key: project.key().into(),
        other_queue: None,
    };
    match read_project(project, ids, ports) {
        Ok(read) => {
            view.items = read.items;
            view.other_queue = read.other_queue;
            for item in &mut view.items {
                item.card_gate = project.card_gate();
                if let Some(answers) = ports.answers {
                    let last_row = item.rows.last().map(|row| match row {
                        JournalRow::Start(start) => start.at(),
                        JournalRow::End(end) => end.at(),
                    });
                    let lock_since = item
                        .item_lock
                        .as_ref()
                        .and_then(ItemLockState::holder)
                        .map(ItemHolder::since);
                    item.answer = pending_current_answer(
                        answers,
                        project.name(),
                        &item.id,
                        last_row,
                        lock_since,
                    )
                    .cloned();
                }
            }
            view.main_branch = read.main_branch;
            if let Some(base_read) = ports.base_read {
                match base_read.base_state(crate::BASE_BRANCH) {
                    Ok(state) => view.base_state = Some(state),
                    Err(e) => view.base_error = Some(tool(&e)),
                }
            }
        }
        Err(problem) => {
            view.items = probed_bare(ports.item_locks, project.name(), ids);
            view.problem = Some(problem);
        }
    }
    view
}

/// Each id (sorted, deduplicated) as a bare item with its item-lock probe.
fn probed_bare(locks: &dyn ItemLocks, project: &str, ids: &[&str]) -> Vec<ItemStatus> {
    let mut sorted: Vec<&str> = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
        .into_iter()
        .map(|id| {
            let mut item = ItemStatus::bare(id);
            probe_lock(&mut item, locks, project);
            item
        })
        .collect()
}

/// Item 064: the problem of a project the queue file does not name while it holds the item
/// locks of `ids` (item 030's text, moved from `shipmaster-cli` unchanged).
pub fn unlisted_problem(ids: &[&str]) -> String {
    let which = match ids {
        [one] => format!("item {one}"),
        _ => format!("items {}", ids.join(", ")),
    };
    format!(
        "the queue file does not name it, but it holds the item lock of {which}, so its work in \
         progress cannot be gathered"
    )
}

/// Item 064: the view of such a project: empty path, limit 0, each id (sorted, deduplicated)
/// with its item-lock probe through `locks.probe` (and its step through `locks.step`), and `unlisted_problem` of those ids.
/// It calls nothing but `locks.probe` and, for a held lock with a holder, `locks.step`
/// (item 098).
pub fn gather_unlisted(name: &str, ids: &[&str], locks: &dyn ItemLocks) -> ProjectView {
    let items = probed_bare(locks, name, ids);
    let sorted: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let problem = unlisted_problem(&sorted);
    ProjectView {
        name: name.into(),
        path: PathBuf::new(),
        wip: 0,
        problem: Some(problem),
        items,
        main_branch: None,
        base_state: None,
        base_error: None,
        card_gate: false,
        unlisted: true,
        key: crate::queue::default_key(name),
        other_queue: None,
    }
}

/// Item 149: what became of the last message a person sent to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingMessageState {
    Queued,
    Working,
    Done,
    NotDelivered,
}
impl PendingMessageState {
    /// "queued", "working", "done", "not_delivered".
    pub fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Working => "working",
            Self::Done => "done",
            Self::NotDelivered => "not_delivered",
        }
    }
}

/// Item 149: the last answer of an item that is not a `hold`, and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingMessage {
    answer: PendingAnswer,
    state: PendingMessageState,
    attempt: Option<(Phase, u32)>,
    result: Option<AttemptResult>,
}
impl PendingMessage {
    pub fn answer(&self) -> &PendingAnswer {
        &self.answer
    }
    pub fn state(&self) -> PendingMessageState {
        self.state
    }
    pub fn attempt(&self) -> Option<(Phase, u32)> {
        self.attempt
    }
    pub fn result(&self) -> Option<AttemptResult> {
        self.result
    }
    fn plain(answer: &PendingAnswer, state: PendingMessageState) -> Self {
        Self {
            answer: answer.clone(),
            state,
            attempt: None,
            result: None,
        }
    }
}

fn row_at(row: &JournalRow) -> Timestamp {
    match row {
        JournalRow::Start(start) => start.at(),
        JournalRow::End(end) => end.at(),
    }
}

/// Item 149: whether `message`, the answer at index `index` of `answers`, is in time for
/// `item`'s rows.
fn message_in_time(
    answers: &[PendingAnswer],
    index: usize,
    project: &str,
    item: &ItemStatus,
) -> bool {
    let message = &answers[index];
    let rows = &item.rows;
    let answered = match message.at_row() {
        None => {
            if !rows.is_empty() {
                return false;
            }
            None
        }
        Some(at) => match rows.iter().rposition(|row| row_at(row) == at) {
            Some(position) => Some(position),
            None => return false,
        },
    };
    let after = answered.map_or(&rows[..], |position| &rows[position + 1..]);
    let only_interrupted = after.iter().all(
        |row| matches!(row, JournalRow::End(end) if end.result() == AttemptResult::Interrupted),
    );
    if !only_interrupted {
        return false;
    }
    let interrupted_ats: Vec<Timestamp> = after.iter().map(row_at).collect();
    !answers[index + 1..].iter().any(|later| {
        later.choice() == PendingChoice::Hold
            && later.project() == project
            && later.item() == item.id
            && (later.at_row() == message.at_row()
                || later
                    .at_row()
                    .is_some_and(|at| interrupted_ats.contains(&at)))
    })
}

/// Item 149: the rules of the state of a message.
fn message_of(
    answers: &[PendingAnswer],
    project: &str,
    item: &ItemStatus,
    entry_done: bool,
) -> Option<PendingMessage> {
    let index = answers.iter().rposition(|answer| {
        answer.project() == project
            && answer.item() == item.id
            && answer.choice() != PendingChoice::Hold
    })?;
    let message = &answers[index];
    let holds = item.item_lock_counts();
    // Its attempt: the last start row that names the message.
    let start = item.rows.iter().rposition(|row| {
        matches!(row, JournalRow::Start(start)
            if start.answer().is_some_and(|answer| answer.at() == message.at()))
    });
    if let Some(position) = start {
        let key = item.rows[position].key();
        let attempt = Some((key.phase(), key.attempt()));
        let end = item.rows[position + 1..].iter().find_map(|row| match row {
            JournalRow::End(end) if end.key() == key => Some(end.result()),
            _ => None,
        });
        // Rules 1 and 2.
        let (state, result) = match end {
            Some(result) => (PendingMessageState::Done, Some(result)),
            None if holds => (PendingMessageState::Working, None),
            None => (PendingMessageState::Done, Some(AttemptResult::Interrupted)),
        };
        return Some(PendingMessage {
            answer: message.clone(),
            state,
            attempt,
            result,
        });
    }
    let plain = |state| Some(PendingMessage::plain(message, state));
    if holds {
        // Rule 3.
        if !message_in_time(answers, index, project, item) {
            return plain(PendingMessageState::NotDelivered);
        }
        // Rule 4.
        let holder = item
            .item_lock
            .as_ref()
            .filter(|lock| lock.held())
            .and_then(ItemLockState::holder);
        if let Some(holder) = holder
            && holder.since() >= message.at()
            && item.step == Some(crate::RunStep::MergeWait)
        {
            return plain(if message.note().is_some() {
                PendingMessageState::NotDelivered
            } else {
                PendingMessageState::Done
            });
        }
        // Rule 5.
        return plain(PendingMessageState::Queued);
    }
    // Rule 6.
    let lock_since = item
        .item_lock
        .as_ref()
        .and_then(ItemLockState::holder)
        .map(ItemHolder::since);
    let current = pending_current_answer(
        answers,
        project,
        &item.id,
        item.rows.last().map(row_at),
        lock_since,
    );
    if !entry_done && current == Some(message) {
        return plain(PendingMessageState::Queued);
    }
    // Rules 7 and 8.
    if item.merged && message.note().is_none() {
        plain(PendingMessageState::Done)
    } else {
        plain(PendingMessageState::NotDelivered)
    }
}

impl StatusView {
    /// The message of one item. `answers`: in file order, without those dated after the clock.
    pub fn message(
        &self,
        project: &str,
        item: &str,
        answers: &[PendingAnswer],
    ) -> Option<PendingMessage> {
        let view = self.project(project)?;
        if view.problem.is_some() {
            return None;
        }
        let status = view.item(item)?;
        let entry_done = self.entries.iter().any(|entry| {
            entry.entry.project() == project && entry.entry.item() == item && entry.word == "done"
        });
        message_of(answers, project, status, entry_done)
    }
    /// The view with each entry's `message`, from the same list.
    pub fn with_messages(mut self, answers: &[PendingAnswer]) -> StatusView {
        let messages: Vec<Option<PendingMessage>> = self
            .entries
            .iter()
            .map(|entry| self.message(entry.entry.project(), entry.entry.item(), answers))
            .collect();
        for (entry, message) in self.entries.iter_mut().zip(messages) {
            entry.message = message;
        }
        self
    }
}
impl StatusEntry {
    /// `None` until `with_messages`.
    pub fn message(&self) -> Option<&PendingMessage> {
        self.message.as_ref()
    }
}

/// One queue entry as the view shows it (item 028).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    entry: QueueEntry,
    word: &'static str,
    start: Option<&'static str>,
    reason: Option<&'static str>,
    phase: Option<Phase>,
    holder: Option<String>,
    area: Option<String>,
    text: String,
    /// Item 069: the choice of its item's answer.
    answer: Option<PendingChoice>,
    /// Item 133: its item's closing; only on a done entry.
    closure: Option<ClosedRow>,
    /// Item 149: its item's message, once `with_messages` gave it.
    message: Option<PendingMessage>,
}
impl StatusEntry {
    /// Item 133: `Some` only when `word()` is "done" and its item's closing counts.
    pub fn closure(&self) -> Option<&ClosedRow> {
        self.closure.as_ref()
    }

    fn new(entry: &QueueEntry, word: &'static str, text: String) -> Self {
        Self {
            entry: entry.clone(),
            word,
            start: None,
            reason: None,
            phase: None,
            holder: None,
            area: None,
            text,
            answer: None,
            closure: None,
            message: None,
        }
    }
    fn waits(entry: &QueueEntry, reason: &'static str, text: String) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new(entry, "waits", text)
        }
    }
    fn person(
        entry: &QueueEntry,
        reason: &'static str,
        phase: Option<Phase>,
        text: String,
    ) -> Self {
        Self {
            reason: Some(reason),
            phase,
            ..Self::new(entry, "waits_for_person", text)
        }
    }
    pub fn entry(&self) -> &QueueEntry {
        &self.entry
    }
    /// Item 135: `false` only when the queue file does not name the entry's item.
    pub fn listed(&self) -> bool {
        self.entry.list() != QueueList::Unlisted
    }
    /// "now", "next", "later" or, item 135, "unlisted".
    pub fn list(&self) -> &'static str {
        match self.entry.list() {
            QueueList::Now => "now",
            QueueList::Next => "next",
            QueueList::Later => "later",
            QueueList::Unlisted => "unlisted",
        }
    }
    pub fn word(&self) -> &'static str {
        self.word
    }
    pub fn start(&self) -> Option<&'static str> {
        self.start
    }
    pub fn reason(&self) -> Option<&'static str> {
        self.reason
    }
    pub fn phase(&self) -> Option<Phase> {
        self.phase
    }
    pub fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }
    pub fn area(&self) -> Option<&str> {
        self.area.as_deref()
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// `orq status`'s view (item 028).
#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    file: PathBuf,
    limits: QueueLimits,
    projects: Vec<ProjectView>,
    /// The file's work-in-progress limit of each project of `projects`, in order.
    allowed: Vec<u32>,
    unread: bool,
    entries: Vec<StatusEntry>,
    in_progress: Vec<(String, String)>,
    sessions: Vec<SlotState>,
    runners: Vec<SlotState>,
    /// Why the held item locks cannot be listed (item 064).
    item_locks_error: Option<String>,
    /// Item 153: the view of the installation queue.
    installation: bool,
}
impl StatusView {
    /// Item 153: true for the view of the installation queue, whose texts name no file.
    pub fn installation(&self) -> bool {
        self.installation
    }
    /// Item 064: why the held item locks cannot be listed; `None` from `status_view`.
    pub fn item_locks_error(&self) -> Option<&str> {
        self.item_locks_error.as_deref()
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn folder(&self) -> PathBuf {
        let mut folder = self.file.as_os_str().to_owned();
        folder.push(".orq");
        folder.into()
    }
    pub fn limits(&self) -> QueueLimits {
        self.limits
    }
    pub fn projects(&self) -> &[ProjectView] {
        &self.projects
    }
    pub fn entries(&self) -> &[StatusEntry] {
        &self.entries
    }
    pub fn in_progress(&self) -> &[(String, String)] {
        &self.in_progress
    }
    pub fn wip_used(&self) -> Option<u32> {
        if self.unread || self.item_locks_error.is_some() {
            return None;
        }
        Some(count(self.in_progress.len()))
    }
    pub fn project_wip_used(&self, name: &str) -> Option<u32> {
        let project = self.projects.iter().find(|project| project.name == name)?;
        if project.problem.is_some() || self.item_locks_error.is_some() {
            return None;
        }
        Some(count(
            self.in_progress
                .iter()
                .filter(|(project, _)| project == name)
                .count(),
        ))
    }
    pub fn slots(&self, kind: SlotKind) -> &[SlotState] {
        match kind {
            SlotKind::Session => &self.sessions,
            SlotKind::Runner => &self.runners,
        }
    }
    pub fn slots_used(&self, kind: SlotKind) -> u32 {
        count(
            self.slots(kind)
                .iter()
                .filter(|slot| slot.name() != "free")
                .count(),
        )
    }
    fn project(&self, name: &str) -> Option<&ProjectView> {
        self.projects.iter().find(|project| project.name == name)
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `*` when whole, else the names joined by `,`.
fn areas_text(areas: &Areas) -> String {
    if areas.is_whole() {
        "*".into()
    } else {
        areas.names().join(",")
    }
}

/// Every control character but tab dropped.
fn shown(text: &str) -> String {
    crate::resume::clean(text)
}

impl fmt::Display for StatusView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!(
            "shipmaster status of {}",
            shown(&self.file.display().to_string())
        ));
        let used = self
            .wip_used()
            .map_or_else(|| "?".to_string(), |n| n.to_string());
        lines.push(format!(
            "limits: work in progress {used} of {}, sessions {} of {}, runners {} of {}",
            self.limits.wip(),
            self.slots_used(SlotKind::Session),
            self.limits.sessions(),
            self.slots_used(SlotKind::Runner),
            self.limits.runners()
        ));
        if let Some(error) = &self.item_locks_error {
            lines.push(format!("item locks cannot be listed: {}", shown(error)));
        }
        for (project, allowed) in self.projects.iter().zip(&self.allowed) {
            if project.unlisted {
                lines.push(format!(
                    "project {}: cannot be read: {}",
                    shown(&project.name),
                    shown(project.problem.as_deref().unwrap_or_default())
                ));
                continue;
            }
            let head = format!(
                "project {} {}",
                shown(&project.name),
                shown(&project.path.display().to_string())
            );
            if let Some(problem) = &project.problem {
                lines.push(format!("{head}: cannot be read: {}", shown(problem)));
                continue;
            }
            let held: Vec<String> = self
                .in_progress
                .iter()
                .filter(|(name, _)| *name == project.name)
                .map(|(_, id)| {
                    let areas = match project.item(id) {
                        Some(item) if !item.old_layout => {
                            item.held_areas.as_ref().map_or("*".into(), areas_text)
                        }
                        _ => "*".into(),
                    };
                    format!("{} ({})", shown(id), shown(&areas))
                })
                .collect();
            let used = if self.item_locks_error.is_some() {
                "?".to_string()
            } else {
                held.len().to_string()
            };
            let mut line = format!("{head}: work in progress {used} of {allowed}");
            if !held.is_empty() {
                line.push_str(": ");
                line.push_str(&held.join(", "));
            }
            if let Some(crate::BaseState::Behind(n)) = project.base_state {
                line.push_str(&format!(
                    "; stale base: main is {} behind the last fetched origin/main",
                    crate::stale_base::commits(n)
                ));
            } else if let Some(error) = &project.base_error {
                line.push_str(&format!("; stale base cannot be read: {}", shown(error)));
            }
            lines.push(line);
        }
        for kind in [SlotKind::Session, SlotKind::Runner] {
            for (k, slot) in self.slots(kind).iter().enumerate() {
                if slot.name() == "free" {
                    continue;
                }
                let state = match (slot.name(), slot.pid(), slot.alive()) {
                    ("held", Some(pid), _) => format!("held by pid {pid}"),
                    ("held", None, _) => "held".into(),
                    ("orphan", Some(pid), Some("session")) => {
                        format!("kept by pid {pid}, whose session still runs")
                    }
                    ("orphan", Some(pid), _) => {
                        format!("kept by pid {pid}, whose process group still runs")
                    }
                    _ => format!("cannot be judged: {}", shown(slot.detail().unwrap_or(""))),
                };
                let mut line = format!("slot {}-{}: {state}", kind.name(), k + 1);
                if let Some(dir) = slot.session_dir() {
                    line.push_str(&format!("; session dir {}", shown(dir)));
                }
                if let Some(path) = slot.path() {
                    line.push_str(&format!("; file {}", shown(&path.display().to_string())));
                }
                lines.push(line);
            }
        }
        // Item 135: an unlisted done entry is counted, not printed.
        let mut unlisted_done = 0usize;
        for entry in &self.entries {
            if !entry.listed() && entry.word == "done" {
                unlisted_done += 1;
                continue;
            }
            let queued = entry.entry();
            let mut line = format!(
                "{} {} {}: {}",
                entry.list(),
                shown(queued.project()),
                shown(queued.item()),
                shown(&entry.text)
            );
            if let Some(choice) = entry.answer {
                line.push_str(&format!("; answered {}", choice.name()));
            }
            let project = self.project(queued.project());
            if let Some(project) = project
                && let Some(item) = project.item(queued.item())
            {
                if project.problem.is_none() {
                    line.push_str(&format!("; areas {}", shown(&areas_text(&item.areas))));
                }
                if let Some(row) = item.rows.last() {
                    let outcome = match row {
                        JournalRow::Start(_) => "started",
                        JournalRow::End(end) => end.result().name(),
                    };
                    line.push_str(&format!(
                        "; last {} {} {outcome}",
                        row.key().phase().name(),
                        row.key().attempt()
                    ));
                }
                // Item 052: a gated project's card gaps, unless the entry already waits on them.
                let shows_card = project.problem.is_none()
                    && project.card_gate
                    && !item.card.complete()
                    && (entry.word == "can_start"
                        || (entry.word == "waits" && entry.reason != Some("card")));
                if shows_card {
                    line.push_str(&format!("; card: {}", shown(&item.card.text())));
                }
                if let Some(error) = &item.item_file_error {
                    line.push_str(&format!("; item file: {}", shown(error)));
                }
                if let Some(error) = &item.item_lock_error {
                    line.push_str(&format!("; item lock: {}", shown(error)));
                }
                if let Some(error) = &item.run_lock_error {
                    line.push_str(&format!("; run lock: {}", shown(error)));
                }
            }
            lines.push(line);
        }
        if unlisted_done > 0 {
            let file = if self.installation {
                String::new()
            } else {
                format!("{} ", shown(&self.file.display().to_string()))
            };
            lines.push(format!(
                "unlisted: {unlisted_done} done; shipmaster status {file}--json lists them"
            ));
        }
        if self.projects.iter().any(ProjectView::base_checked) {
            lines.push(
                "stale base: checked against the last fetched origin/main; shipmaster status never \
                 fetches"
                    .into(),
            );
        } else {
            lines.push("stale base: not checked; shipmaster status never fetches".into());
        }
        f.write_str(&lines.join("\n"))
    }
}

/// `running`, with the pid of its holder when known.
fn running_text(item: Option<&ItemStatus>) -> String {
    let pid = item.and_then(|item| {
        let locked = item
            .item_lock
            .as_ref()
            .filter(|state| state.held())
            .and_then(ItemLockState::holder)
            .map(ItemHolder::pid);
        locked.or_else(|| item.run_lock.as_ref().and_then(RunHolder::pid))
    });
    match pid {
        Some(pid) => format!("running (pid {pid})"),
        None => "running".into(),
    }
}

/// The text `orq status` gives an entry that waits for `reason` while every project of the
/// queue file can be read (items 028 and 036). `None` for `StaleBase`, whose text names the
/// project's path and base (item 031). The match is exhaustive: a new variant adds its arm.
pub fn wait_reason_text(reason: &WaitReason) -> Option<String> {
    Some(match reason {
        WaitReason::OtherQueue(other) => format!(
            "waits: another shipmaster queue runs this project: {}",
            other.text()
        ),
        WaitReason::NoFacts => "waits: no facts".into(),
        WaitReason::OverallLimit { used, allowed } => {
            format!("waits: overall limit, {used} of {allowed} in progress")
        }
        WaitReason::UnknownProject => "waits: unknown project".into(),
        WaitReason::NotInNow => "waits: not in Now".into(),
        WaitReason::NotListed => "waits: not in the queue file".into(),
        WaitReason::StartedAlready => "waits: started already".into(),
        WaitReason::AreaHeld { holder, area } if area == "*" => {
            format!("waits: shares the whole project with item {holder}")
        }
        WaitReason::AreaHeld { holder, area } => {
            format!("waits: shares area {area} with item {holder}")
        }
        WaitReason::ProjectLimit { used, allowed } => {
            format!("waits: project limit, {used} of {allowed} in progress")
        }
        WaitReason::StaleBase => return None,
        WaitReason::Card { gaps } => {
            format!("waits: discovery card: {}", crate::card::gaps_text(gaps))
        }
    })
}

/// `wait_reason_text` for a reason that has one (every reason but `StaleBase`).
fn shared_wait_text(reason: &WaitReason) -> String {
    wait_reason_text(reason).unwrap_or_default()
}

fn status_entry(
    planned: &PlannedEntry,
    project: Option<&ProjectView>,
    first_unread: Option<&str>,
    locks_unlisted: bool,
) -> StatusEntry {
    let entry = planned.entry();
    let item = project.and_then(|project| project.item(entry.item()));
    let unread_project = project
        .and_then(|project| project.problem.as_ref())
        .is_some();
    match planned.state() {
        EntryState::Running => StatusEntry::new(entry, "running", running_text(item)),
        EntryState::CanStart(kind) => {
            let start = match kind {
                StartKind::Fresh => "fresh",
                StartKind::Resume => "resume",
            };
            StatusEntry {
                start: Some(start),
                ..StatusEntry::new(entry, "can_start", format!("can start ({start})"))
            }
        }
        EntryState::Waits(reason) => match reason {
            WaitReason::NoFacts
                if unread_project && item.is_some_and(ItemStatus::item_lock_counts) =>
            {
                StatusEntry::new(entry, "running", running_text(item))
            }
            WaitReason::NoFacts if unread_project => StatusEntry::waits(
                entry,
                "project_unread",
                format!("waits: project {} cannot be read", entry.project()),
            ),
            WaitReason::OverallLimit { .. } if first_unread.is_some() => StatusEntry::waits(
                entry,
                "overall_unknown",
                format!(
                    "waits: overall work in progress unknown, project {} cannot be read",
                    first_unread.unwrap_or_default()
                ),
            ),
            WaitReason::OverallLimit { .. } if locks_unlisted => StatusEntry::waits(
                entry,
                "overall_unknown",
                "waits: overall work in progress unknown, item locks cannot be listed".into(),
            ),
            WaitReason::StaleBase => {
                StatusEntry::waits(entry, "stale_base", stale_base_text(project))
            }
            WaitReason::AreaHeld { holder, area } => StatusEntry {
                holder: Some(holder.clone()),
                area: Some(area.clone()),
                ..StatusEntry::waits(entry, "area_held", shared_wait_text(reason))
            },
            WaitReason::OtherQueue(_) => {
                StatusEntry::waits(entry, "other_queue", shared_wait_text(reason))
            }
            WaitReason::NoFacts => StatusEntry::waits(entry, "no_facts", shared_wait_text(reason)),
            WaitReason::OverallLimit { .. } => {
                StatusEntry::waits(entry, "overall_limit", shared_wait_text(reason))
            }
            WaitReason::UnknownProject => {
                StatusEntry::waits(entry, "unknown_project", shared_wait_text(reason))
            }
            WaitReason::NotListed => {
                StatusEntry::waits(entry, "not_listed", shared_wait_text(reason))
            }
            WaitReason::NotInNow => {
                StatusEntry::waits(entry, "not_in_now", shared_wait_text(reason))
            }
            WaitReason::StartedAlready => {
                StatusEntry::waits(entry, "started_already", shared_wait_text(reason))
            }
            WaitReason::ProjectLimit { .. } => {
                StatusEntry::waits(entry, "project_limit", shared_wait_text(reason))
            }
            WaitReason::Card { .. } => StatusEntry::waits(entry, "card", shared_wait_text(reason)),
        },
        EntryState::WaitsForPerson(reason) => {
            let ended = |reason: &'static str, phase: Phase, how: &str| {
                StatusEntry::person(
                    entry,
                    reason,
                    Some(phase),
                    format!("waits for a person: {} {how}", phase.name()),
                )
            };
            match reason {
                PersonReason::Refused(p) => ended("refused", *p, "ended refused"),
                PersonReason::Failed(p) => ended("failed", *p, "ended failed"),
                PersonReason::WrongTest(p) => ended("wrong_test", *p, "ended wrong_test"),
                PersonReason::OkEnd(p) => ended("ok_end", *p, "ended ok"),
                PersonReason::TwoInterrupts(p) => {
                    ended("two_interrupts", *p, "was interrupted twice in a row")
                }
                PersonReason::NoRows => StatusEntry::person(
                    entry,
                    "no_rows",
                    None,
                    "waits for a person: its worktree has no journal row".into(),
                ),
                PersonReason::BranchExists => {
                    let branches = item
                        .map(|item| item.branches.join(", "))
                        .unwrap_or_default();
                    StatusEntry::person(
                        entry,
                        "branch_exists",
                        None,
                        format!("waits for a person: branch {branches} exists and has no worktree"),
                    )
                }
                PersonReason::OldLayout => {
                    let branch = project
                        .and_then(|project| project.main_branch.clone())
                        .unwrap_or_default();
                    StatusEntry::person(
                        entry,
                        "old_layout",
                        None,
                        format!(
                            "waits for a person: branch {branch} is checked out in the project \
                             checkout"
                        ),
                    )
                }
            }
        }
        EntryState::Done => match item.and_then(ItemStatus::closure) {
            Some(closed) => StatusEntry {
                closure: Some(closed.clone()),
                ..StatusEntry::new(
                    entry,
                    "done",
                    format!(
                        "done, closed by {} ({} {})",
                        closed.by(),
                        closed.source().name(),
                        closed.reference()
                    ),
                )
            },
            None => StatusEntry::new(entry, "done", "done".into()),
        },
    }
}

/// The text of an entry that waits for its project's base (item 031).
fn stale_base_text(project: Option<&ProjectView>) -> String {
    let pull = |project: &ProjectView| {
        format!(
            "run git -C {} pull --ff-only",
            shown(&project.path.display().to_string())
        )
    };
    match project {
        Some(project) => match (project.base_state, &project.base_error) {
            (Some(crate::BaseState::Behind(n)), _) => format!(
                "waits: stale base, main is {} behind the last fetched origin/main; {}",
                crate::stale_base::commits(n),
                pull(project)
            ),
            (_, Some(error)) => format!("waits: stale base, it cannot be read: {error}"),
            _ => format!("waits: stale base; {}", pull(project)),
        },
        None => "waits: stale base".into(),
    }
}

/// Item 135: the file's entries, then one `Unlisted` entry for each item the journal knows
/// that the file does not name, by project in the order of `spec.projects()`, then by id.
fn with_unlisted(spec: &QueueSpec, projects: &[ProjectView]) -> Vec<QueueEntry> {
    let mut entries = spec.entries().to_vec();
    let mut seen: Vec<&str> = Vec::new();
    for queued in spec.projects() {
        let name = queued.name();
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let Some(project) = projects
            .iter()
            .find(|project| project.name == name && project.problem.is_none())
        else {
            continue;
        };
        let mut ids: Vec<&str> = project
            .items
            .iter()
            .filter(|item| item.journal)
            .map(ItemStatus::id)
            .filter(|id| {
                !spec
                    .entries()
                    .iter()
                    .any(|entry| entry.project() == name && entry.item() == *id)
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        entries.extend(
            ids.into_iter()
                .map(|id| QueueEntry::new(name, id, QueueList::Unlisted)),
        );
    }
    entries
}

/// Plans the queue from the gathered projects and builds the view; pure (item 028).
pub fn status_view(
    spec: &QueueSpec,
    projects: &[ProjectView],
    sessions: &[SlotState],
    runners: &[SlotState],
) -> StatusView {
    build_view(spec, projects, sessions, runners, None)
}

/// Item 064: `status_view` when the held item locks cannot be listed: work in progress
/// unknown, overall and per project, and an entry held by the overall limit waits with
/// reason `overall_unknown`.
pub fn status_view_locks_unlisted(
    spec: &QueueSpec,
    projects: &[ProjectView],
    sessions: &[SlotState],
    runners: &[SlotState],
    error: &ToolError,
) -> StatusView {
    build_view(spec, projects, sessions, runners, Some(tool(error)))
}

fn build_view(
    spec: &QueueSpec,
    projects: &[ProjectView],
    sessions: &[SlotState],
    runners: &[SlotState],
    item_locks_error: Option<String>,
) -> StatusView {
    let first_unread = projects
        .iter()
        .find(|project| project.problem.is_some())
        .map(|project| project.name.as_str());
    let unread = first_unread.is_some();
    let locks_unlisted = item_locks_error.is_some();
    let facts: Vec<ProjectFacts> = projects.iter().filter_map(ProjectView::facts).collect();
    let entries = with_unlisted(spec, projects);
    let plan = plan_queue_failing_closed(
        &entries,
        spec.projects(),
        &facts,
        &spec.limits(),
        &[],
        unread || locks_unlisted,
    );
    let find = |name: &str| projects.iter().find(|project| project.name == name);
    let entries = plan
        .entries()
        .iter()
        .map(|planned| {
            let project = find(planned.entry().project());
            let mut entry = status_entry(planned, project, first_unread, locks_unlisted);
            entry.answer = project
                .and_then(|project| project.item(planned.entry().item()))
                .and_then(|item| item.answer.as_ref())
                .map(PendingAnswer::choice);
            entry
        })
        .collect();
    let allowed = projects
        .iter()
        .map(|project| {
            spec.projects()
                .iter()
                .find(|queued| queued.name() == project.name)
                .map_or(project.wip, QueueProject::wip)
        })
        .collect();
    StatusView {
        file: spec.file().into(),
        limits: spec.limits(),
        projects: projects.into(),
        allowed,
        unread,
        entries,
        in_progress: plan.in_progress().to_vec(),
        sessions: sessions.into(),
        runners: runners.into(),
        item_locks_error,
        installation: spec.installation(),
    }
}

impl<'a> StatusPorts<'a> {
    /// Item 069: the queue file's answers, in file order.
    pub fn with_answers(mut self, answers: &'a [PendingAnswer]) -> Self {
        self.answers = Some(answers);
        self
    }
}
impl ItemStatus {
    /// Item 069: the answer that holds for this item.
    pub fn answer(&self) -> Option<&PendingAnswer> {
        self.answer.as_ref()
    }
}
impl StatusEntry {
    /// Item 069: the choice of its item's answer, in every state.
    pub fn answer(&self) -> Option<PendingChoice> {
        self.answer
    }
}
