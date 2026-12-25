//! Item 022: the queue's values and its pure planner.
use crate::{AttemptResult, DiscoveryCard, DiscoveryGap, JournalRow, Phase, Timestamp};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum QueueList {
    Now,
    Next,
    Later,
    Unlisted,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    project: String,
    item: String,
    list: QueueList,
}
impl QueueEntry {
    pub fn new(project: &str, item: &str, list: QueueList) -> Self {
        Self {
            project: project.into(),
            item: item.into(),
            list,
        }
    }
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn list(&self) -> QueueList {
        self.list
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueProject {
    name: String,
    wip: u32,
    path: Option<PathBuf>,
    card_gate: bool,
    key: String,
}
/// Item 119: a project's default key, its name in upper case.
pub(crate) fn default_key(name: &str) -> String {
    name.to_ascii_uppercase()
}
impl QueueProject {
    /// Item 119: the queue file's `key`; the reader checks its form. A second call
    /// replaces it.
    pub fn with_key(mut self, key: &str) -> QueueProject {
        self.key = key.into();
        self
    }
    /// Item 119: the key shown before the project's item ids: the queue file's `key`,
    /// else the project's name in upper case.
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn new(name: &str, wip: u32) -> Self {
        Self {
            name: name.into(),
            wip,
            path: None,
            card_gate: false,
            key: default_key(name),
        }
    }
    /// The queue file's `card_gate = true`: a fresh item of this project needs a complete card.
    pub fn with_card_gate(mut self) -> QueueProject {
        self.card_gate = true;
        self
    }
    /// `false` unless `with_card_gate` was called.
    pub fn card_gate(&self) -> bool {
        self.card_gate
    }
    /// Sets the project's canonical folder; a second call replaces it.
    pub fn with_path(mut self, path: &Path) -> QueueProject {
        self.path = Some(path.to_owned());
        self
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn wip(&self) -> u32 {
        self.wip
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueLimits {
    wip: u32,
    sessions: u32,
    runners: u32,
}
impl QueueLimits {
    pub fn new(wip: u32, sessions: u32, runners: u32) -> Self {
        Self {
            wip,
            sessions,
            runners,
        }
    }
    pub fn wip(&self) -> u32 {
        self.wip
    }
    pub fn sessions(&self) -> u32 {
        self.sessions
    }
    pub fn runners(&self) -> u32 {
        self.runners
    }
}
impl Default for QueueLimits {
    fn default() -> Self {
        Self::new(2, 2, 1)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Areas {
    names: Vec<String>,
}
impl Areas {
    pub fn whole() -> Self {
        Self { names: Vec::new() }
    }
    pub fn named(names: &[&str]) -> Self {
        let mut names: Vec<String> = names
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| (*name).into())
            .collect();
        if names.iter().any(|name| name == "*") {
            return Self::whole();
        }
        names.sort();
        names.dedup();
        Self { names }
    }
    pub fn is_whole(&self) -> bool {
        self.names.is_empty()
    }
    pub fn names(&self) -> &[String] {
        &self.names
    }
    pub fn shared_with(&self, other: &Areas) -> Option<String> {
        if self.is_whole() || other.is_whole() {
            return Some("*".into());
        }
        self.names
            .iter()
            .find(|name| other.names.contains(name))
            .cloned()
    }
    /// The whole project when either is; else the union of the names.
    fn join(&self, other: &Areas) -> Areas {
        if self.is_whole() || other.is_whole() {
            return Areas::whole();
        }
        let mut names = self.names.clone();
        names.extend(other.names.iter().cloned());
        names.sort();
        names.dedup();
        Areas { names }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ItemFacts {
    id: String,
    worktree: bool,
    old_layout: bool,
    branch: bool,
    item_lock: bool,
    run_lock: bool,
    recorded_areas: Option<Areas>,
    areas: Areas,
    rows: Vec<JournalRow>,
    card: Option<DiscoveryCard>,
    /// Item 065: the journal's merge row follows every other non-draft row of the item.
    merged: bool,
    /// Item 069: the time of the item's current, unspent `retry` answer.
    retry: Option<Timestamp>,
    /// Item 146: that answer is a verdict, which also passes a `wrong_test` end.
    verdict: bool,
}
impl ItemFacts {
    /// Item 065: the journal's merge row comes after every other non-draft row of the item.
    pub fn with_merged(mut self) -> Self {
        self.merged = true;
        self
    }

    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            worktree: false,
            old_layout: false,
            branch: false,
            item_lock: false,
            run_lock: false,
            recorded_areas: None,
            areas: Areas::whole(),
            rows: Vec::new(),
            card: None,
            merged: false,
            retry: None,
            verdict: false,
        }
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The item's card. Without it, a gated fresh start waits as `Unread`.
    pub fn with_card(mut self, card: DiscoveryCard) -> Self {
        self.card = Some(card);
        self
    }
    pub fn with_worktree(mut self) -> Self {
        self.worktree = true;
        self
    }
    pub fn with_old_layout(mut self) -> Self {
        self.old_layout = true;
        self
    }
    pub fn with_branch(mut self) -> Self {
        self.branch = true;
        self
    }
    pub fn with_item_lock(mut self) -> Self {
        self.item_lock = true;
        self
    }
    pub fn with_run_lock(mut self) -> Self {
        self.run_lock = true;
        self
    }
    pub fn with_recorded_areas(mut self, areas: Areas) -> Self {
        self.recorded_areas = Some(areas);
        self
    }
    pub fn with_areas(mut self, areas: Areas) -> Self {
        self.areas = areas;
        self
    }
    pub fn with_rows(mut self, rows: &[JournalRow]) -> Self {
        self.rows = rows
            .iter()
            .filter(|row| row.key().item() == self.id && row.key().phase() != Phase::Draft)
            .cloned()
            .collect();
        self
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFacts {
    project: String,
    stale_base: bool,
    items: Vec<ItemFacts>,
    /// Item 163: another queue file's queue plans this project.
    other_queue: Option<crate::OtherQueue>,
}
impl ProjectFacts {
    /// Item 163: another queue file's queue plans this project; its Now entries wait.
    pub fn with_other_queue(mut self, other: crate::OtherQueue) -> Self {
        self.other_queue = Some(other);
        self
    }
    pub fn new(project: &str) -> Self {
        Self {
            project: project.into(),
            stale_base: false,
            items: Vec::new(),
            other_queue: None,
        }
    }
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn with_stale_base(mut self) -> Self {
        self.stale_base = true;
        self
    }
    pub fn with_item(mut self, item: ItemFacts) -> Self {
        self.items.push(item);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StartKind {
    Fresh,
    Resume,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueStart {
    project: String,
    item: String,
    kind: StartKind,
    areas: Areas,
}
impl QueueStart {
    pub fn new(project: &str, item: &str, kind: StartKind, areas: Areas) -> Self {
        Self {
            project: project.into(),
            item: item.into(),
            kind,
            areas,
        }
    }
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn item(&self) -> &str {
        &self.item
    }
    pub fn kind(&self) -> StartKind {
        self.kind
    }
    pub fn areas(&self) -> &Areas {
        &self.areas
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedHere {
    start: QueueStart,
    alive: bool,
    /// Item 069: when this process started it; `None` when the start has no time.
    at: Option<Timestamp>,
}
impl StartedHere {
    pub fn new(start: QueueStart, alive: bool) -> Self {
        Self {
            start,
            alive,
            at: None,
        }
    }
    pub fn start(&self) -> &QueueStart {
        &self.start
    }
    pub fn alive(&self) -> bool {
        self.alive
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WaitReason {
    OtherQueue(crate::OtherQueue),
    UnknownProject,
    NoFacts,
    NotInNow,
    NotListed,
    StartedAlready,
    StaleBase,
    AreaHeld {
        holder: String,
        area: String,
    },
    ProjectLimit {
        used: u32,
        allowed: u32,
    },
    OverallLimit {
        used: u32,
        allowed: u32,
    },
    /// Item 052: a gated project's fresh item whose discovery card has gaps.
    Card {
        gaps: Vec<DiscoveryGap>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PersonReason {
    Refused(Phase),
    Failed(Phase),
    WrongTest(Phase),
    OkEnd(Phase),
    TwoInterrupts(Phase),
    NoRows,
    BranchExists,
    OldLayout,
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EntryState {
    Running,
    CanStart(StartKind),
    Waits(WaitReason),
    WaitsForPerson(PersonReason),
    Done,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedEntry {
    entry: QueueEntry,
    state: EntryState,
}
impl PlannedEntry {
    pub fn new(entry: QueueEntry, state: EntryState) -> Self {
        Self { entry, state }
    }
    pub fn entry(&self) -> &QueueEntry {
        &self.entry
    }
    pub fn state(&self) -> &EntryState {
        &self.state
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QueuePlan {
    starts: Vec<QueueStart>,
    entries: Vec<PlannedEntry>,
    in_progress: Vec<(String, String)>,
}
impl QueuePlan {
    pub fn starts(&self) -> &[QueueStart] {
        &self.starts
    }
    pub fn entries(&self) -> &[PlannedEntry] {
        &self.entries
    }
    pub fn in_progress(&self) -> &[(String, String)] {
        &self.in_progress
    }
}

/// Merges a repeated item's facts so that every fact counts (choice 12).
fn merge_item(into: &mut ItemFacts, other: &ItemFacts) {
    into.worktree |= other.worktree;
    into.old_layout |= other.old_layout;
    into.branch |= other.branch;
    into.item_lock |= other.item_lock;
    into.run_lock |= other.run_lock;
    into.recorded_areas = match (into.recorded_areas.take(), &other.recorded_areas) {
        (Some(a), Some(b)) => Some(a.join(b)),
        (Some(a), None) => Some(a),
        (None, b) => b.clone(),
    };
    into.areas = into.areas.join(&other.areas);
    // Item 065: the rows and the merge come from one view, never one from each.
    if into.rows.is_empty() && !into.merged {
        into.rows = other.rows.clone();
        into.merged = other.merged;
        into.retry = other.retry;
        into.verdict = other.verdict;
    }
    // Item 052: a recorded card wins over none; among them, the first incomplete one.
    into.card = match (into.card.take(), &other.card) {
        (None, b) => b.clone(),
        (Some(a), Some(b)) if a.complete() && !b.complete() => Some(b.clone()),
        (Some(a), _) => Some(a),
    };
}

struct MergedProject {
    stale_base: bool,
    other_queue: Option<crate::OtherQueue>,
    items: BTreeMap<String, ItemFacts>,
}

fn merge_facts(facts: &[ProjectFacts]) -> BTreeMap<String, MergedProject> {
    let mut merged: BTreeMap<String, MergedProject> = BTreeMap::new();
    for project in facts {
        let entry = merged
            .entry(project.project.clone())
            .or_insert_with(|| MergedProject {
                stale_base: false,
                other_queue: None,
                items: BTreeMap::new(),
            });
        entry.stale_base |= project.stale_base;
        if entry.other_queue.is_none() {
            entry.other_queue = project.other_queue.clone();
        }
        for item in &project.items {
            match entry.items.get_mut(&item.id) {
                Some(existing) => merge_item(existing, item),
                None => {
                    entry.items.insert(item.id.clone(), item.clone());
                }
            }
        }
    }
    merged
}

/// What an item in progress holds, and whether it runs.
struct Holding {
    areas: Areas,
    runs: bool,
    old_layout: bool,
}

fn is_ok_end_after_red(row: &JournalRow) -> Option<Phase> {
    match row {
        JournalRow::Start(_) => None,
        JournalRow::End(end) => match (end.result(), end.key().phase()) {
            (_, Phase::Draft) => None,
            (AttemptResult::Ok, Phase::Green) => Some(Phase::Green),
            (AttemptResult::Ok, Phase::Fix) => Some(Phase::Fix),
            (AttemptResult::Ok, Phase::Red)
            | (AttemptResult::WrongTest, _)
            | (AttemptResult::Refused, _)
            | (AttemptResult::Failed, _)
            | (AttemptResult::Interrupted, _) => None,
        },
    }
}

/// Step 4: an ended row that needs a person.
fn ended_reason(row: &JournalRow) -> Option<PersonReason> {
    match row {
        JournalRow::Start(_) => None,
        JournalRow::End(end) => {
            let phase = end.key().phase();
            match end.result() {
                AttemptResult::Refused => Some(PersonReason::Refused(phase)),
                AttemptResult::Failed => Some(PersonReason::Failed(phase)),
                AttemptResult::WrongTest => Some(PersonReason::WrongTest(phase)),
                AttemptResult::Ok | AttemptResult::Interrupted => None,
            }
        }
    }
}

/// The two most recent end rows of `phase` are both `interrupted`.
fn two_interrupts(rows: &[JournalRow], phase: Phase) -> bool {
    let mut ends = rows.iter().rev().filter_map(|row| match row {
        JournalRow::End(end) if end.key().phase() == phase => Some(end.result()),
        JournalRow::Start(_) | JournalRow::End(_) => None,
    });
    matches!(
        (ends.next(), ends.next()),
        (
            Some(AttemptResult::Interrupted),
            Some(AttemptResult::Interrupted)
        )
    )
}

/// Step 8, the resume rule as an allow-list: `None` resumes.
fn resume_refusal(rows: &[JournalRow]) -> Option<PersonReason> {
    let Some(last) = rows.last() else {
        return Some(PersonReason::NoRows);
    };
    let phase = last.key().phase();
    let counted = || {
        if two_interrupts(rows, phase) {
            Some(PersonReason::TwoInterrupts(phase))
        } else {
            None
        }
    };
    match last {
        JournalRow::Start(_) => counted(),
        JournalRow::End(end) => match (end.result(), phase) {
            (_, Phase::Draft) => None,
            (AttemptResult::Ok, Phase::Red) => None,
            (AttemptResult::Interrupted, Phase::Red | Phase::Green | Phase::Fix) => counted(),
            (AttemptResult::Ok, Phase::Green | Phase::Fix) => Some(PersonReason::OkEnd(phase)),
            (AttemptResult::Refused, Phase::Red | Phase::Green | Phase::Fix) => {
                Some(PersonReason::Refused(phase))
            }
            (AttemptResult::Failed, Phase::Red | Phase::Green | Phase::Fix) => {
                Some(PersonReason::Failed(phase))
            }
            (AttemptResult::WrongTest, Phase::Red | Phase::Green | Phase::Fix) => {
                Some(PersonReason::WrongTest(phase))
            }
        },
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Pure: reads nothing and writes nothing (item 022's Behavior).
pub fn plan_queue(
    entries: &[QueueEntry],
    projects: &[QueueProject],
    facts: &[ProjectFacts],
    limits: &QueueLimits,
    started_here: &[StartedHere],
) -> QueuePlan {
    let merged = merge_facts(facts);
    let mut allowed_by_project: BTreeMap<&str, (u32, bool)> = BTreeMap::new();
    for project in projects {
        let allowed = allowed_by_project
            .entry(&project.name)
            .or_insert((project.wip, false));
        allowed.0 = allowed.0.min(project.wip);
        allowed.1 |= project.card_gate;
    }

    // What is held before any entry (steps 1 and 2).
    let mut held: BTreeMap<(String, String), Holding> = BTreeMap::new();
    for (project, facts) in &merged {
        for (id, item) in &facts.items {
            let runs = item.item_lock || item.run_lock;
            if !(item.worktree || item.old_layout || runs) {
                continue;
            }
            let areas = if item.old_layout {
                Areas::whole()
            } else {
                item.recorded_areas.clone().unwrap_or_else(Areas::whole)
            };
            held.insert(
                (project.clone(), id.clone()),
                Holding {
                    areas,
                    runs,
                    old_layout: item.old_layout,
                },
            );
        }
    }
    let mut live: BTreeSet<(String, String)> = BTreeSet::new();
    for here in started_here.iter().filter(|here| here.alive) {
        let key = (here.start.project.clone(), here.start.item.clone());
        match held.get_mut(&key) {
            Some(holding) => {
                holding.areas = holding.areas.join(&here.start.areas);
                holding.runs = true;
            }
            None => {
                held.insert(
                    key.clone(),
                    Holding {
                        areas: here.start.areas.clone(),
                        runs: true,
                        old_layout: false,
                    },
                );
            }
        }
        live.insert(key);
    }
    let in_progress: Vec<(String, String)> = held.keys().cloned().collect();

    let order = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.list == QueueList::Now)
        .chain(
            entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.list != QueueList::Now),
        );
    let mut states: Vec<Option<EntryState>> = vec![None; entries.len()];
    let mut starts = Vec::new();
    for (index, entry) in order {
        let state = decide(
            entry,
            &allowed_by_project,
            &merged,
            limits,
            started_here,
            &mut held,
            &mut live,
            &mut starts,
        );
        if let Some(slot) = states.get_mut(index) {
            *slot = Some(state);
        }
    }
    QueuePlan {
        starts,
        entries: entries
            .iter()
            .zip(states)
            .map(|(entry, state)| {
                PlannedEntry::new(
                    entry.clone(),
                    state.unwrap_or(EntryState::Waits(WaitReason::NoFacts)),
                )
            })
            .collect(),
        in_progress,
    }
}

#[allow(clippy::too_many_arguments)]
fn decide(
    entry: &QueueEntry,
    allowed_by_project: &BTreeMap<&str, (u32, bool)>,
    merged: &BTreeMap<String, MergedProject>,
    limits: &QueueLimits,
    started_here: &[StartedHere],
    held: &mut BTreeMap<(String, String), Holding>,
    live: &mut BTreeSet<(String, String)>,
    starts: &mut Vec<QueueStart>,
) -> EntryState {
    let key = (entry.project.clone(), entry.item.clone());
    // 1. Unknown project.
    let Some(&(allowed, gated)) = allowed_by_project.get(entry.project.as_str()) else {
        return EntryState::Waits(WaitReason::UnknownProject);
    };
    let project = merged.get(&entry.project);
    let fallback = ItemFacts::new(&entry.item);
    let item = project
        .and_then(|project| project.items.get(&entry.item))
        .unwrap_or(&fallback);
    // 2. Running.
    if item.item_lock || item.run_lock || live.contains(&key) {
        return EntryState::Running;
    }
    // 3. No facts.
    let Some(project) = project else {
        return EntryState::Waits(WaitReason::NoFacts);
    };
    // Item 065: a merge after every other non-draft row of the item, with no checkout.
    if item.merged && !item.worktree && !item.old_layout {
        return EntryState::Done;
    }
    let last = item.rows.last();
    // Item 069: a current, unspent `retry` answer.
    let retry = item.retry;
    // 4. An ended row that needs a person; a `retry` passes a `refused` or `failed` end.
    if let Some(reason) = last.and_then(ended_reason)
        && (retry.is_none() || (matches!(reason, PersonReason::WrongTest(_)) && !item.verdict))
    {
        return EntryState::WaitsForPerson(reason);
    }
    // 5. A branch with no checkout; an `ok` end is not done without a merge (item 158).
    if item.branch && !item.worktree && !item.old_layout {
        return match last.and_then(is_ok_end_after_red) {
            Some(phase) => EntryState::WaitsForPerson(PersonReason::OkEnd(phase)),
            None => EntryState::WaitsForPerson(PersonReason::BranchExists),
        };
    }
    // 6. The old layout.
    if item.old_layout {
        return EntryState::WaitsForPerson(PersonReason::OldLayout);
    }
    // 7. An `ok` end after red; a `retry` passes it.
    if retry.is_none()
        && let Some(phase) = last.and_then(is_ok_end_after_red)
    {
        return EntryState::WaitsForPerson(PersonReason::OkEnd(phase));
    }
    // 8. The resume rule; a `retry` passes it.
    let resume = item.worktree;
    if resume
        && retry.is_none()
        && let Some(reason) = resume_refusal(&item.rows)
    {
        return EntryState::WaitsForPerson(reason);
    }
    // 9. Not in Now; item 135: an entry the queue file does not name never starts.
    match entry.list {
        QueueList::Now => {}
        QueueList::Unlisted => return EntryState::Waits(WaitReason::NotListed),
        QueueList::Next | QueueList::Later => return EntryState::Waits(WaitReason::NotInNow),
    }
    // 9a. Item 163: another queue file's queue plans the project.
    if let Some(other) = &project.other_queue {
        return EntryState::Waits(WaitReason::OtherQueue(other.clone()));
    }
    // 10. Started already; with a `retry`, only a start older than the answer is passed.
    if started_here.iter().any(|here| {
        here.start.project == entry.project
            && here.start.item == entry.item
            && match (here.at, retry) {
                (Some(at), Some(retry)) => at >= retry,
                _ => true,
            }
    }) {
        return EntryState::Waits(WaitReason::StartedAlready);
    }
    // 10a. The discovery card (item 052): a gated project's fresh start needs a complete one.
    if !resume && gated {
        match &item.card {
            Some(card) if card.complete() => {}
            Some(card) => {
                return EntryState::Waits(WaitReason::Card {
                    gaps: card.gaps().to_vec(),
                });
            }
            None => {
                return EntryState::Waits(WaitReason::Card {
                    gaps: vec![DiscoveryGap::Unread],
                });
            }
        }
    }
    // 11. The stale base.
    if !resume && project.stale_base {
        return EntryState::Waits(WaitReason::StaleBase);
    }
    // 12. The area lock.
    let areas = item.areas.clone();
    let holder = held
        .iter()
        .filter(|((p, i), _)| *p == entry.project && *i != entry.item)
        .filter(|(_, holding)| !resume || holding.runs || holding.old_layout)
        .find_map(|((_, i), holding)| {
            areas
                .shared_with(&holding.areas)
                .map(|area| (i.clone(), area))
        });
    if let Some((holder, area)) = holder {
        return EntryState::Waits(WaitReason::AreaHeld { holder, area });
    }
    if !resume {
        // 13. The project limit.
        let used = count(held.keys().filter(|(p, _)| *p == entry.project).count());
        if used >= allowed {
            return EntryState::Waits(WaitReason::ProjectLimit { used, allowed });
        }
        // 14. The overall limit.
        let used = count(held.len());
        if used >= limits.wip {
            return EntryState::Waits(WaitReason::OverallLimit {
                used,
                allowed: limits.wip,
            });
        }
    }
    // 15. Start.
    let kind = if resume {
        StartKind::Resume
    } else {
        StartKind::Fresh
    };
    starts.push(QueueStart::new(
        &entry.project,
        &entry.item,
        kind,
        areas.clone(),
    ));
    match held.get_mut(&key) {
        Some(holding) => {
            holding.areas = holding.areas.join(&areas);
            holding.runs = true;
        }
        None => {
            held.insert(
                key.clone(),
                Holding {
                    areas,
                    runs: true,
                    old_layout: false,
                },
            );
        }
    }
    live.insert(key);
    EntryState::CanStart(kind)
}

impl ItemFacts {
    /// Item 069: the item has a current, unspent `retry` answer given at `at`.
    pub fn with_retry(mut self, at: Timestamp) -> Self {
        self.retry = Some(at);
        self
    }
}
impl StartedHere {
    /// Item 069: this process started it at `at`.
    pub fn with_at(mut self, at: Timestamp) -> Self {
        self.at = Some(at);
        self
    }
}

impl ItemFacts {
    /// Item 146: as `with_retry`, and a `wrong_test` end does not hold the item.
    pub fn with_verdict(mut self, at: Timestamp) -> Self {
        self.retry = Some(at);
        self.verdict = true;
        self
    }
}
