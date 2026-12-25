//! The read use cases of ADR-012 (item 094): `status`, `pending`, `answer` and `report`,
//! with the wiring of the adapters they read through. Each takes typed input and returns a
//! typed result or a `Refusal`; none reads argv, prints or exits. `answer` appends one line
//! to the queue file's answers file.
use crate::evidence::EvidenceFiles;
use crate::rules::{Environment, SessionCommand, session_refusal};
use shipmaster_adapter_agent::AgentCli;
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_item_files::{ItemFiles, QueueFile};
use shipmaster_adapter_journal::{
    AnswerFiles, ItemLockFiles, JournalFiles, ProjectQueueFiles, SlotFiles, SystemClock,
    imported_queue,
};
use shipmaster_adapter_shipcraft::ShipcraftCli;
use shipmaster_core::{
    BASE_BRANCH, BranchFacts, BranchFiles, ItemLockList, JudgeRead, Lane, Numbers,
    PENDING_NOTE_BYTES, PendingAnswer, PendingAnswerStore, PendingChoice, PendingNote,
    PendingNoteProblem, PendingView, ProjectView, QueueEntry, QueueSource, QueueSpec, Refusal,
    RepairRead, Sha, ShipcraftReport, SlotKind, SlotProbe, SlotState, StatusPorts, StatusView,
    Timestamp, VcsDirs, VcsHistory, VcsRead, WallClock, WrongTestFiles, WrongTestStore,
    gather_project, gather_unlisted, is_lock_path, pending_answer, pending_answer_store_refusal_at,
    pending_answer_with_note, pending_answered_text, pending_change_text,
    pending_checkout_dirty_refusal, pending_note_refusal, pending_view,
    queue_file_imported_refusal, status_view, status_view_locks_unlisted,
};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A queue file read: its spec and its view (item 028).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueRead {
    pub spec: QueueSpec,
    pub view: StatusView,
}

/// What `orq answer` wrote: the view it answered from, the answer, and its line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub view: PendingView,
    pub answer: PendingAnswer,
    pub text: String,
}

/// The queue file read of `status`, `pending` and `answer`, refused as `orq` refuses it.
pub(crate) fn read_queue(file: &Path) -> Result<QueueSpec, Refusal> {
    let spec = QueueFile::new()
        .read(file)
        .map_err(|refused| refused.refusal().clone())?;
    match imported(&spec) {
        Some(refusal) => Err(refusal),
        None => Ok(spec),
    }
}

/// Item 164: the refusal of a queue file that was imported into the installation queue, or
/// is being; the look after the queue file's own checks and before its folder is read.
pub(crate) fn imported(spec: &QueueSpec) -> Option<Refusal> {
    imported_queue(spec.file()).map(|imported| queue_file_imported_refusal(spec.file(), &imported))
}

/// Item 164: `refusal`, or the import's refusal when the file was imported meanwhile (the
/// second look, of a step that refused because the import moved the folder).
pub(crate) fn or_imported(spec: &QueueSpec, refusal: Refusal) -> Refusal {
    imported(spec).unwrap_or(refusal)
}

/// Item 153: the queue file read as `read_queue` reads it, marked as the installation queue
/// when `installation` is true.
pub(crate) fn read_queue_at(file: &Path, installation: bool) -> Result<QueueSpec, Refusal> {
    let spec = read_queue(file)?;
    Ok(if installation {
        spec.at_installation()
    } else {
        spec
    })
}

/// `orq status <file>` (item 028): reads without writing, takes no lock a run waits for,
/// never fetches.
pub fn status(file: &Path) -> Result<QueueRead, Refusal> {
    status_at(file, false)
}

/// `status` of `file`; `installation`: the installation queue, whose texts name no file
/// (item 153).
pub fn status_at(file: &Path, installation: bool) -> Result<QueueRead, Refusal> {
    let spec = read_queue_at(file, installation)?;
    // Item 149: the answers are read once; the view and the messages use the same list.
    let answers = read_answers(&spec);
    let view = queue_view_with(&spec, &answers).with_messages(&answers);
    Ok(QueueRead { spec, view })
}

/// `orq pending <file>` (item 053); `program` is the `orq` the view's commands name.
pub fn pending(file: &Path, program: &Path) -> Result<PendingView, Refusal> {
    pending_at(file, false, program)
}

/// `pending` of `file`; `installation`: the installation queue, whose texts name no file
/// (item 153).
pub fn pending_at(file: &Path, installation: bool, program: &Path) -> Result<PendingView, Refusal> {
    let spec = read_queue_at(file, installation)?;
    let view = queue_view(&spec);
    let mut pending = pending_view(&spec, &view, &EvidenceFiles, program);
    // Item 138: one `shipcraft report --json` per project with an entry to look up; any
    // answer but a report is dropped, and the entries stay as they are.
    for project in pending.merge_projects(&view) {
        let Some(path) = view
            .projects()
            .iter()
            .find(|pv| pv.name() == project)
            .map(ProjectView::path)
        else {
            continue;
        };
        let shipcraft =
            ShipcraftCli::new(path).with_deadlines(MERGE_READ_DEADLINE, MERGE_READ_DEADLINE);
        if let Ok(Some(read)) = shipcraft.delivery() {
            pending = pending.with_merges(&view, &project, &read, program);
        }
    }
    // Item 141: the committed facts of each wrong-test entry's checkout; a read that fails
    // leaves the entry as it is.
    for (id, folder) in pending.repair_checkouts(&view) {
        if let Some(read) = repair_read(&folder) {
            pending = pending.with_repair(&spec, &view, &id, &read, program);
        }
    }
    // Item 146: the branch, the head and the kept report of each entry that may take a
    // verdict; a read that fails leaves the entry as it is.
    for (id, folder, green) in pending.judge_checkouts(&view) {
        if let Some(read) = judge_read(&pending, &id, &folder, green) {
            pending = pending.with_judge(&view, &id, &read);
        }
    }
    Ok(pending)
}

/// Item 146: `with_judge` for the entry `id` alone, when its rows allow a verdict.
fn judged_view(pending: PendingView, view: &StatusView, id: &str) -> PendingView {
    let found = pending
        .judge_checkouts(view)
        .into_iter()
        .find(|(entry, _, _)| entry == id);
    match found.and_then(|(_, folder, green)| judge_read(&pending, id, &folder, green)) {
        Some(read) => pending.with_judge(view, id, &read),
        None => pending,
    }
}

/// Item 146: what `pending` reads in `folder` with git and files alone: the branch, the head
/// and the report kept for green attempt `green` of the entry's item; `None` when the branch
/// or the head cannot be read.
fn judge_read(pending: &PendingView, id: &str, folder: &Path, green: u32) -> Option<JudgeRead> {
    let item = pending
        .entries()
        .iter()
        .find(|entry| entry.id() == id)?
        .item()?
        .to_owned();
    let git = GitCli::new(folder);
    let branch = git.current_branch().ok()?;
    let head = Sha::parse(&git.head().ok()?)?;
    let kept = git
        .common_dir()
        .ok()
        .and_then(|common| {
            JournalFiles::new()
                .kept_report(&common, &item, green)
                .ok()?
        })
        .and_then(|path| {
            let report = ItemFiles::new(folder).read_kept(&path).ok()??;
            Some((path, report))
        });
    Some(JudgeRead::new(
        &branch,
        head,
        kept.as_ref().map(|(path, report)| (path.as_path(), report)),
    ))
}

/// Item 141: what `pending` reads in `folder` with git alone: the branch, the head, the paths
/// its last commit changed and, when that commit changed a lock, the paths changed since the
/// base and the `state` of each lock among them, from the branch's last commit. Never the
/// working tree; `None` when a read fails.
fn repair_read(folder: &Path) -> Option<RepairRead> {
    let git = GitCli::new(folder);
    let branch = git.current_branch().ok()?;
    let head = Sha::parse(&git.head().ok()?)?;
    let head_changed = git.changed_by_head().ok()?;
    if !head_changed.iter().any(|path| is_lock_path(path)) {
        return None;
    }
    let committed = git.changed_since(BASE_BRANCH).ok()?;
    let mut in_head: Vec<&str> = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    for lock in committed.iter().filter(|path| is_lock_path(path)) {
        let text = git.file_at(&branch, lock).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        in_head.push(lock);
        if value.get("state").and_then(serde_json::Value::as_str) == Some("open") {
            open.push(lock);
        }
    }
    let committed: Vec<&str> = committed.iter().map(String::as_str).collect();
    let head_changed: Vec<&str> = head_changed.iter().map(String::as_str).collect();
    let facts = BranchFacts::new(Lane::Behavior)
        .with_committed(&committed)
        .with_open_locks(&open)
        .with_in_head(&in_head)
        .with_head_changed(&head_changed);
    Some(RepairRead::new(&branch, head, facts))
}

/// Item 138, choice 6: how long `pending` waits for one `shipcraft report --json`.
const MERGE_READ_DEADLINE: Duration = Duration::from_secs(10);

/// `orq answer <file> <id> retry|hold` (items 069 and 082): refused in an agent session;
/// otherwise appends the answer under the answers' lock.
pub fn answer(
    file: &Path,
    id: &str,
    choice: PendingChoice,
    program: &Path,
    env: &Environment,
) -> Result<Answered, Refusal> {
    answer_at(file, false, id, choice, program, env)
}

/// Item 161: `answer`; `installation`: the installation queue, whose texts name no file.
pub fn answer_at(
    file: &Path,
    installation: bool,
    id: &str,
    choice: PendingChoice,
    program: &Path,
    env: &Environment,
) -> Result<Answered, Refusal> {
    if let Some(refusal) = session_refusal(SessionCommand::Answer, env) {
        return Err(refusal);
    }
    let spec = read_queue_at(file, installation)?;
    // Item 164: a step that refuses after the first look because the import moved the
    // folder, or the answers' lock that finds it imported, gives the import's refusal.
    let answered = (|| -> Result<Answered, Refusal> {
        let store = AnswerFiles::new(&spec.folder());
        if let Err(e) = store.answers() {
            return Err(pending_answer_store_refusal_at(
                spec.file(),
                &e,
                installation,
            ));
        }
        // The clock is read before the view: a run that takes the item lock after the view
        // records a `since` not older than this answer, so it spends a `retry`.
        let at = SystemClock.now();
        let view = queue_view(&spec);
        let pending = pending_view(&spec, &view, &EvidenceFiles, program);
        // Item 146: the read of a verdict, for the entry it answers, whatever the choice.
        let pending = judged_view(pending, &view, id);
        let answer = pending_answer(&pending, id, choice, at)?;
        if let Err(e) = store.append(&answer) {
            return Err(pending_answer_store_refusal_at(
                spec.file(),
                &e,
                installation,
            ));
        }
        let text = pending_answered_text(&answer);
        Ok(Answered {
            view: pending,
            answer,
            text,
        })
    })();
    answered.map_err(|refusal| or_imported(&spec, refusal))
}

/// `orq report <project> [<item>]` (items 019 and 041): reads the journal, then
/// `shipcraft report --json` once; the numbers carry the notices.
pub fn report(project: &str, item: Option<&str>) -> Result<Numbers, Refusal> {
    let git = GitCli::new(Path::new(project));
    let shipcraft = ShipcraftCli::new(Path::new(project));
    shipmaster_core::report_numbers(project, item, &git, &JournalFiles::new(), &shipcraft)
}

/// Item 069: the answers a view reads at `now`; one dated after it (a clock stepped back,
/// or written by hand) is dropped, the others keep their order.
pub fn current_answers(answers: Vec<PendingAnswer>, now: Timestamp) -> Vec<PendingAnswer> {
    answers
        .into_iter()
        .filter(|answer| answer.at() <= now)
        .collect()
}

/// The view `orq status` and `orq pending` read: the queue file's projects gathered with the
/// held item locks of its folder, as the loop gathers them (item 064). When the locks cannot
/// be listed, the view fails closed, as the loop does.
fn queue_view(spec: &QueueSpec) -> StatusView {
    queue_view_with(spec, &read_answers(spec))
}

/// Item 069: the queue file's answers; one that cannot be read gives no answer
/// (`current_answers` drops one dated after the clock).
fn read_answers(spec: &QueueSpec) -> Vec<PendingAnswer> {
    current_answers(
        AnswerFiles::new(&spec.folder())
            .answers()
            .unwrap_or_default(),
        SystemClock.now(),
    )
}

/// `queue_view` with the answers already read.
fn queue_view_with(spec: &QueueSpec, answers: &[PendingAnswer]) -> StatusView {
    match ItemLockFiles::new(&spec.folder()).held_items() {
        Ok(held) => {
            let extra: Vec<(&str, &str)> = held
                .iter()
                .map(|(project, item)| (project.as_str(), item.as_str()))
                .collect();
            let (projects, sessions, runners) = gather_queue(spec, &extra, answers);
            status_view(spec, &projects, &sessions, &runners)
        }
        Err(e) => {
            let (projects, sessions, runners) = gather_queue(spec, &[], answers);
            status_view_locks_unlisted(spec, &projects, &sessions, &runners, &e)
        }
    }
}

/// Gathers every project of the queue file and probes its slots, all without writing
/// (item 028). `extra` adds `(project, item)` ids to gather beyond the entries (item 030).
fn gather_queue(
    spec: &QueueSpec,
    extra: &[(&str, &str)],
    answers: &[PendingAnswer],
) -> (Vec<ProjectView>, Vec<SlotState>, Vec<SlotState>) {
    let projects = gather_projects_with(spec, extra, answers);
    let slots = SlotFiles::new(&spec.folder(), Arc::new(AgentCli::new()));
    let limits = spec.limits();
    let sessions = (1..=limits.sessions())
        .map(|k| slots.probe_slot(SlotKind::Session, k))
        .collect();
    let runners = (1..=limits.runners())
        .map(|k| slots.probe_slot(SlotKind::Runner, k))
        .collect();
    (projects, sessions, runners)
}

/// The queue's fetch of one project's base: `GitCli::fetch_base` in its checkout (item 031).
pub(crate) struct GitBaseFetch;
impl shipmaster_core::BaseFetch for GitBaseFetch {
    fn fetch(
        &self,
        project: &shipmaster_core::QueueProject,
        base: &str,
    ) -> Result<shipmaster_core::BaseState, shipmaster_core::ToolError> {
        match project.path() {
            Some(path) => shipmaster_core::RemoteBase::fetch_base(&GitCli::new(path), base),
            None => Err(shipmaster_core::ToolError::Failed {
                what: "git fetch".into(),
                detail: format!(
                    "the queue file gives no path for project {}",
                    project.name()
                ),
            }),
        }
    }
}

/// `gather_queue`'s project part: every project of the queue file, read without writing and
/// with no slot probe (items 028 and 030), then each project of `extra` the file does not
/// name, as a project that cannot be read (items 030 and 064).
pub(crate) fn gather_projects(spec: &QueueSpec, extra: &[(&str, &str)]) -> Vec<ProjectView> {
    gather_projects_with(spec, extra, &read_answers(spec))
}

/// `gather_projects` with the answers already read.
fn gather_projects_with(
    spec: &QueueSpec,
    extra: &[(&str, &str)],
    answers: &[PendingAnswer],
) -> Vec<ProjectView> {
    let folder = spec.folder();
    let item_locks = ItemLockFiles::new(&folder);
    let journal = JournalFiles::new();
    let mut views: Vec<ProjectView> = spec
        .projects()
        .iter()
        .map(|project| {
            let name = project.name();
            let ids: Vec<&str> = spec
                .entries()
                .iter()
                .filter(|entry| entry.project() == name)
                .map(QueueEntry::item)
                .chain(
                    extra
                        .iter()
                        .filter(|(p, _)| *p == name)
                        .map(|(_, item)| *item),
                )
                .collect();
            let path = project.path().unwrap_or(Path::new(""));
            let git = GitCli::new(path);
            let items = ItemFiles::new(path);
            gather_project(
                project,
                &ids,
                &StatusPorts::new(&git, &journal, &journal, &item_locks, &items)
                    .with_base_read(&git)
                    .with_answers(answers)
                    .with_queue_read(&ProjectQueueFiles, spec.file()),
            )
        })
        .collect();
    // A held item lock of a project the file no longer names (for example removed while
    // its run goes on) still counts toward overall work in progress, but its facts cannot
    // be gathered: fail closed, as for a project that cannot be read.
    let mut unlisted: Vec<(&str, Vec<&str>)> = Vec::new();
    for (project, item) in extra {
        if spec.projects().iter().any(|p| p.name() == *project) {
            continue;
        }
        match unlisted.iter_mut().find(|(p, _)| p == project) {
            Some((_, items)) => items.push(item),
            None => unlisted.push((project, vec![item])),
        }
    }
    for (project, items) in unlisted {
        views.push(gather_unlisted(project, &items, &item_locks));
    }
    views
}

/// Item 145: `answer`, with a note read from `note` after the refusal inside a session: at
/// most one byte over `PENDING_NOTE_BYTES`, then checked before the queue file is read. With
/// a worktree, its changes refuse the note, and the clock and the entry are read once more.
pub fn answer_with_note(
    file: &Path,
    id: &str,
    choice: PendingChoice,
    note: &mut dyn std::io::Read,
    program: &Path,
    env: &Environment,
) -> Result<Answered, Refusal> {
    answer_with_note_at(file, false, id, choice, note, program, env)
}

/// Item 161: `answer_with_note`; `installation` as `answer_at` takes it.
pub fn answer_with_note_at(
    file: &Path,
    installation: bool,
    id: &str,
    choice: PendingChoice,
    note: &mut dyn std::io::Read,
    program: &Path,
    env: &Environment,
) -> Result<Answered, Refusal> {
    if let Some(refusal) = session_refusal(SessionCommand::Answer, env) {
        return Err(refusal);
    }
    let note = read_note(id, note)?;
    let spec = read_queue_at(file, installation)?;
    // Item 164: a step that refuses after the first look because the import moved the
    // folder, or the answers' lock that finds it imported, gives the import's refusal.
    let answered = (|| -> Result<Answered, Refusal> {
        let store = AnswerFiles::new(&spec.folder());
        if let Err(e) = store.answers() {
            return Err(pending_answer_store_refusal_at(
                spec.file(),
                &e,
                installation,
            ));
        }
        let at = SystemClock.now();
        let view = queue_view(&spec);
        let mut pending = judged_view(
            pending_view(&spec, &view, &EvidenceFiles, program),
            &view,
            id,
        );
        let mut answer = pending_answer_with_note(&pending, id, choice, at, &note)?;
        // Item 146: the check of the worktree and the second read are only for a `retry`.
        let worktree = pending
            .entries()
            .iter()
            .find(|entry| entry.id() == id)
            .and_then(|entry| entry.worktree())
            .map(Path::to_path_buf)
            .filter(|_| !choice.is_verdict());
        if let Some(worktree) = worktree {
            // A read that fails (the folder is gone) takes the answer.
            if let Ok(paths) = GitCli::new(&worktree).changed_paths()
                && !paths.is_empty()
            {
                return Err(pending_checkout_dirty_refusal(id, &worktree, &paths));
            }
            // A run may have gone on during that read: the answer is made from a second read.
            let at = SystemClock.now();
            let view = queue_view(&spec);
            pending = judged_view(
                pending_view(&spec, &view, &EvidenceFiles, program),
                &view,
                id,
            );
            answer = pending_answer_with_note(&pending, id, choice, at, &note)?;
        }
        if let Err(e) = store.append(&answer) {
            return Err(pending_answer_store_refusal_at(
                spec.file(),
                &e,
                installation,
            ));
        }
        // Item 147: a change names the PR and the head it is for.
        let entry = pending.entries().iter().find(|entry| entry.id() == id);
        let text = match entry {
            Some(entry) if choice == PendingChoice::Change => pending_change_text(entry, &answer),
            _ => pending_answered_text(&answer),
        };
        Ok(Answered {
            view: pending,
            answer,
            text,
        })
    })();
    answered.map_err(|refusal| or_imported(&spec, refusal))
}

/// Item 145: the note on `input`, read up to one byte over the limit.
fn read_note(id: &str, input: &mut dyn std::io::Read) -> Result<PendingNote, Refusal> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    let limit = PENDING_NOTE_BYTES as u64 + 1;
    if let Err(e) = input.take(limit).read_to_end(&mut bytes) {
        return Err(pending_note_refusal(
            id,
            &format!("standard input cannot be read: {e}"),
        ));
    }
    if bytes.len() > PENDING_NOTE_BYTES {
        return Err(pending_note_refusal(id, "it is over 8192 bytes"));
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Err(pending_note_refusal(id, "it is not UTF-8"));
    };
    PendingNote::new(&text).map_err(|problem| {
        pending_note_refusal(
            id,
            match problem {
                PendingNoteProblem::Empty => "it is empty",
                PendingNoteProblem::TooLong => "it is over 8192 bytes",
            },
        )
    })
}
