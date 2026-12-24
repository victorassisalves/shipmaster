//! The `orq run` use case (item 095, ADR-012): it wires the adapters to the core's ports,
//! holds the run's state (item 079's `RunState`, folded from each typed event before the
//! entry point's sink sees it) and picks the interrupt refusal from it. Two steps, because
//! the signal handlers go in between: [`check_and_prepare`] applies the run's safety rules
//! and builds what the run holds (item 100), the entry installs its handlers, then
//! [`PreparedRun::run_until_cancelled`] runs the run on a thread of its own and returns its
//! result or, once the cancel is set, the interrupted outcome (item 081). A cancelled run
//! returns: every adapter of the run gives `Cancelled` once the caller's cancel is set, so the
//! core takes no step after it and releases the run lock (item 096).
use crate::rules::{Environment, RunRequest, clean, run_checks};
use shipmaster_adapter_agent::events::ItemEvents;
use shipmaster_adapter_agent::{AgentCli, DraftCli, SESSION_MARKERS};
use shipmaster_adapter_git::GitCli;
use shipmaster_adapter_github::GhCli;
use shipmaster_adapter_item_files::ItemFiles;
use shipmaster_adapter_journal::{
    AnswerFiles, ItemLockFiles, JournalFiles, SlotFiles, SystemClock,
};
use shipmaster_adapter_notify::CommandNotifier;
use shipmaster_adapter_shipcraft::ShipcraftCli;
use shipmaster_core::{
    AgentRunner, Caps, CheckoutRun, DraftRunner, FixPorts, GreenPorts, ItemCheckout, ItemLockGuard,
    ItemRun, ItemSource, JournalPorts, Notice, Notifier, Phase, Plan, PrPorts, QueueSpec, Refusal,
    ResumePorts, RunEvent, RunPorts, RunState, ShipcraftPr, SlotPorts, SlottedAgents, SlottedDraft,
    SlottedPr, ToolError, WallClock, WorktreePorts, interrupted_change_refusal,
    interrupted_fix_refusal, interrupted_pr_refusal, interrupted_refusal,
    interrupted_repair_refusal,
};
use shipmaster_platform::{Cancel, Outcome, until_cancelled};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The branch every item starts from in 0.1 (a later item adds `--base`).
const BASE: &str = shipmaster_core::BASE_BRANCH;
/// How long each agent session (the RED, the GREEN, or a mechanical item's one session) may
/// run in 0.1.
const SESSION_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// The sleep between two reads of the merge wait (item 009 choice 10).
const POLL: Duration = Duration::from_secs(30);
/// How long the interrupt waits for the journal's end of the open attempt (item 012).
const JOURNAL_BOUND: Duration = Duration::from_secs(1);
/// Item 096: the longest step of the run's clock.
const CLOCK_STEP: Duration = Duration::from_millis(100);
/// Item 096: how often `returned_within` reads the returned flag.
const RETURNED_POLL: Duration = Duration::from_millis(10);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The flags of a write `orq run` that are not safety inputs (items 018 and 020).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// `--pack` (item 018).
    pub pack: bool,
    /// `--ci-cap` and `--review-cap`; `None` takes `shipmaster_core::DEFAULT_CAPS` (item 020).
    pub ci_cap: Option<u8>,
    pub review_cap: Option<u8>,
    /// `--merge-wait` in minutes (item 020).
    pub merge_wait: Option<u32>,
    /// Item 096: the run's own lock on its item (a `--queue` run's) ends when the run
    /// returns; `false`, the default, keeps it until the process exits (item 027).
    pub lock_ends_with_run: bool,
}

/// A write `orq run`'s checks (item 093's `run_checks`, in their order, its refusal returned
/// unchanged), then what the run holds: the only way to a `PreparedRun` (item 100).
pub fn check_and_prepare(
    request: &RunRequest<'_>,
    options: RunOptions,
    env: &Environment,
) -> Result<PreparedRun, Refusal> {
    let checked = run_checks(request, env)?;
    let (project, item) = (request.project.to_owned(), request.item.to_owned());
    // Item 029: every session gets `ORQ_SESSION=<item id>`.
    let session = ItemFiles::new(Path::new(&project))
        .load(&item)
        .map(|spec| spec.id().to_owned())
        .unwrap_or_else(|_| item.clone());
    let queue = checked
        .queue
        .zip(checked.queue_project)
        .map(|(spec, project)| QueueRun { spec, project });
    let worktree_run = request.worktree.then(|| (project.clone(), item.clone()));
    Ok(PreparedRun {
        project,
        item,
        pack: options.pack,
        caps: Caps {
            ci: options.ci_cap.unwrap_or(shipmaster_core::DEFAULT_CAPS.ci),
            review: options
                .review_cap
                .unwrap_or(shipmaster_core::DEFAULT_CAPS.review),
        },
        merge_wait: options.merge_wait,
        session,
        queue,
        draft: request.draft,
        notifier: checked.notifier.map(|program| program.0),
        state: Arc::new(Mutex::new(RunState::default())),
        worktree_run,
        item_lock: checked.item_lock,
        lock_ends_with_run: options.lock_ends_with_run,
    })
}

/// What `orq run --queue=<file>` read before the run (item 026).
struct QueueRun {
    spec: QueueSpec,
    /// Item 098: the queue file's name of the project, its item lock's.
    project: String,
}

/// Item 096: the adapters `run_until_cancelled` builds with the caller's cancel (choice 10).
struct Wired {
    agents: Arc<AgentCli>,
    draft: Option<Arc<DraftCli>>,
    journal: Arc<JournalFiles>,
    /// With `--queue`: the slot files, probed through `agents` (item 026).
    slots: Option<SlotFiles>,
}

/// Item 096: sets its flag when it drops, after the run returned or was never run.
struct Returned(Arc<AtomicBool>);
impl Drop for Returned {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Item 096: the work `until_cancelled` runs; its fields drop in this order.
struct Work {
    run: PreparedRun,
    wired: Wired,
    returned: Returned,
}
impl Work {
    fn run(
        self,
        cancel: Cancel,
        notice: Arc<dyn Fn(&str) + Send + Sync>,
        progress: Box<dyn FnMut(&RunEvent) + Send>,
    ) -> Result<ItemRun, Refusal> {
        // Locals drop in reverse order, on a panic too: `returned` last.
        let returned = self.returned;
        let wired = self.wired;
        let result = self.run.run(&wired, cancel, notice, progress);
        drop(wired);
        drop(returned);
        result
    }
}

/// What a write run holds between [`check_and_prepare`] and
/// [`PreparedRun::run_until_cancelled`].
pub struct PreparedRun {
    project: String,
    item: String,
    pack: bool,
    caps: Caps,
    merge_wait: Option<u32>,
    /// Item 036: the `ORQ_SESSION` value `shipcraft pr` gets, the one `AgentCli` carries.
    session: String,
    queue: Option<QueueRun>,
    /// `--draft` (item 049).
    draft: bool,
    notifier: Option<CommandNotifier>,
    state: Arc<Mutex<RunState>>,
    worktree_run: Option<(String, String)>,
    /// The item lock of a `--queue` run (items 027 and 100): dropping a prepared run that
    /// never ran releases it; `run_until_cancelled` forgets it first, so it then holds until
    /// the process exits, unless `lock_ends_with_run` (item 096): then it drops when the run
    /// returns.
    item_lock: Option<ItemLockGuard>,
    lock_ends_with_run: bool,
}

/// The handle the cancel branch of [`PreparedRun::run_until_cancelled`] uses (item 079 choice
/// 7, item 081).
#[derive(Clone)]
pub struct RunHandle {
    agents: Arc<AgentCli>,
    draft: Option<Arc<DraftCli>>,
    journal: Arc<JournalFiles>,
    notifier: Option<CommandNotifier>,
    state: Arc<Mutex<RunState>>,
    worktree_run: Option<(String, String)>,
}

impl PreparedRun {
    /// The handle the cancel branch of [`PreparedRun::run_until_cancelled`] uses (item 079
    /// choice 7, item 081), over the wired adapters (item 096).
    fn handle(&self, wired: &Wired) -> RunHandle {
        RunHandle {
            agents: Arc::clone(&wired.agents),
            draft: wired.draft.clone(),
            journal: Arc::clone(&wired.journal),
            notifier: self.notifier.clone(),
            state: Arc::clone(&self.state),
            worktree_run: self.worktree_run.clone(),
        }
    }

    /// Item 096: the agent runners, the journal and the slots, each given the caller's cancel.
    fn wire(&self, cancel: &Cancel) -> Wired {
        // Item 116: one item's events, shared by its runners so that `seq` grows across them.
        let events = self.queue.as_ref().map(|queue| {
            ItemEvents::new(
                &queue.spec.folder(),
                &format!("{}-{}", queue.project, self.item),
            )
        });
        let runner = || {
            let agents = AgentCli::new()
                .with_item(&self.session)
                .with_cancel(cancel.clone());
            match &events {
                Some(events) => agents.with_events(events.clone()),
                None => agents,
            }
        };
        let agents = Arc::new(runner());
        let draft = self.draft.then(|| Arc::new(DraftCli::new(runner())));
        let slots = self.queue.as_ref().map(|queue| {
            SlotFiles::new(&queue.spec.folder(), Arc::clone(&agents) as _)
                .with_cancel(cancel.clone())
        });
        Wired {
            agents,
            draft,
            journal: Arc::new(JournalFiles::new().with_cancel(cancel.clone())),
            slots,
        }
    }

    /// Item 081: runs the item on a thread of its own and returns its result; once `cancel` is
    /// set (within 10 ms), stops the draft session, the agent session and the notify program,
    /// ends the journal's open attempt within 1 s and returns `RunEnd::Interrupted`. A cancel
    /// already set starts nothing. A thread that cannot start is `Finished(Err(refusal))`.
    /// Item 096: the run's thread returns too, and `Interrupted::returned_within` waits for it.
    pub fn run_until_cancelled(
        mut self,
        cancel: &Cancel,
        notice: Arc<dyn Fn(&str) + Send + Sync>,
        progress: Box<dyn FnMut(&RunEvent) + Send>,
    ) -> RunEnd {
        // Item 027: from here on, the item lock's open file keeps the lock until the process
        // exits, however it exits, and its text stays (before the cancel check, item 100).
        // Item 096: with `lock_ends_with_run`, it drops with the run instead.
        if !self.lock_ends_with_run
            && let Some(guard) = self.item_lock.take()
        {
            std::mem::forget(guard);
        }
        let wired = self.wire(cancel);
        let handle = self.handle(&wired);
        let returned = Arc::new(AtomicBool::new(false));
        let work = Work {
            run: self,
            wired,
            returned: Returned(Arc::clone(&returned)),
        };
        let token = cancel.clone();
        // A resumed panic of the run is not caught here: it ends the process (L4).
        match until_cancelled(cancel, move || work.run(token, notice, progress)) {
            // Choice 6: a cancel set as the run returned wins over its result.
            Ok(Outcome::Finished(result)) if !cancel.is_cancelled() => RunEnd::Finished(result),
            Ok(_) => RunEnd::Interrupted(handle.interrupted(returned)),
            Err(error) => RunEnd::Finished(Err(Refusal::new(
                "shipmaster",
                "shipmaster run cannot start its run thread",
                &error.to_string(),
                "run shipmaster run again; if it fails again, report the detail",
            ))),
        }
    }

    /// Runs the item: `run_with_fixes_events`, or `run_in_worktree_events` with `--worktree`.
    /// Each event is folded into the run state, then given to `progress`. Every git, gh and
    /// shipcraft adapter is wired `with_cancel(cancel)`; `notice` is the slot decorators' sink.
    /// Item 096: once the cancel is set, neither sink gets an event or a line, and the run
    /// state folds nothing more. Consumes the prepared run, so its item lock drops here.
    fn run(
        self,
        wired: &Wired,
        cancel: Cancel,
        notice: Arc<dyn Fn(&str) + Send + Sync>,
        mut progress: Box<dyn FnMut(&RunEvent) + Send>,
    ) -> Result<ItemRun, Refusal> {
        let notice_cancel = cancel.clone();
        let gated_notice = move |line: &str| {
            if !notice_cancel.is_cancelled() {
                notice(line);
            }
        };
        let notifier = self.notifier.as_ref().map(|inner| CancelledNotifier {
            inner,
            cancel: &cancel,
        });
        let clock = RunClock::new(cancel.clone());
        let queue = match (&self.queue, &wired.slots) {
            (Some(queue), Some(slots)) => Some((&queue.spec, slots, queue.project.as_str())),
            _ => None,
        };
        let settings = Settings {
            pack: self.pack,
            caps: self.caps,
            merge_wait: self.merge_wait,
            notifier: notifier.as_ref().map(|n| n as &dyn Notifier),
            queue,
            session: &self.session,
            draft: wired.draft.as_deref(),
            cancel: &cancel,
            notice: &gated_notice,
            clock: &clock,
        };
        let state = Arc::clone(&self.state);
        let (project, item) = (self.project.as_str(), self.item.as_str());
        // Item 098: a queue run records its step beside its item lock.
        let steps = self.queue.as_ref().map(|queue| {
            (
                ItemLockFiles::new(&queue.spec.folder()),
                queue.project.as_str(),
            )
        });
        // Item 095 choice 6: the state holds the event before the entry's sink sees it.
        let mut sink = |event: &RunEvent| {
            if cancel.is_cancelled() {
                return;
            }
            let (before, after) = {
                let mut state = lock(&state);
                let before = state.step();
                state.apply(event);
                (before, state.step())
            };
            // Item 098: written outside the state's lock; a failed write changes nothing.
            if let (Some((files, name)), Some(step)) = (&steps, after)
                && before != after
            {
                let _ = files.write_step(name, item, step);
            }
            progress(event);
        };
        if self.worktree_run.is_some() {
            let path = Path::new(project);
            let items = ItemFiles::new(path);
            let git = GitCli::new(path).with_cancel(cancel.clone());
            let lock = JournalFiles::new().with_cancel(cancel.clone());
            let checkout = Checkout {
                agents: &wired.agents,
                journal: &wired.journal,
                settings: &settings,
            };
            let ports = WorktreePorts::new(&items, &git, &git, &lock, &SystemClock, &checkout);
            shipmaster_core::run_in_worktree_events(project, item, BASE, &ports, &mut sink)
        } else {
            run_item(
                project,
                item,
                BASE,
                &wired.agents,
                &wired.journal,
                &settings,
                &mut sink,
            )
        }
    }
}

impl RunHandle {
    /// Item 081, the cancel branch: stops the draft session, then the agent session (keeping
    /// what it ran), then the notify program, ends the journal's open attempt within 1 s and
    /// takes the run state, all inside one `catch_unwind`: when a stop panics, the outcome
    /// holds no session and state, and `Interrupted::refusal` gives `None`. `returned` is set
    /// once the run's thread has returned (item 096).
    fn interrupted(self, returned: Arc<AtomicBool>) -> Interrupted {
        let picked = catch_unwind(AssertUnwindSafe(|| {
            if let Some(draft) = &self.draft {
                DraftRunner::stop(draft.as_ref());
            }
            let session = self.agents.stop_session();
            if let Some(notifier) = &self.notifier {
                notifier.stop();
            }
            end_open_attempt_bounded(Arc::clone(&self.journal));
            let state = lock(&self.state).clone();
            (session, state)
        }))
        .ok();
        Interrupted {
            handle: self,
            picked,
            returned,
        }
    }

    /// With `--worktree`, while the worktree is kept: the line written before the refusal.
    pub fn worktree_kept(&self) -> Option<String> {
        let state = lock(&self.state).clone();
        let run = self.worktree_run.as_ref();
        worktree_kept_line(&state, run.map(|(p, i)| (p.as_str(), i.as_str())))
    }
}

/// The interrupted refusal for `signal` from the run state: repair, else fix, else PR, else
/// the plain one (items 008, 013, 015 and 038; item 079 choice 7).
pub fn interrupt_refusal(
    signal: &str,
    session: Option<(Phase, &str)>,
    state: &RunState,
) -> Refusal {
    let branch = state.branch();
    if let (Some(repair), Some(branch)) = (state.repair(), branch) {
        return interrupted_repair_refusal(
            signal,
            session,
            branch,
            repair.stash,
            repair.repaired,
            &repair.report,
        );
    }
    match (state.pr_stage(), branch, state.fix_round()) {
        (Some(Some(pr)), Some(branch), Some(head)) => {
            interrupted_fix_refusal(signal, branch, pr, &head, session)
        }
        // Item 151: a change committed and not read on its PR yet.
        (Some(Some(pr)), Some(branch), None) if let Some(change) = state.unread_change() => {
            interrupted_change_refusal(signal, branch, pr, &change)
        }
        (Some(pr), Some(branch), _) => interrupted_pr_refusal(signal, branch, pr),
        _ => interrupted_refusal(signal, session, branch, BASE),
    }
}

/// Item 017's worktree-kept line, from the state and `--worktree`'s `(project, item)`.
pub fn worktree_kept_line(state: &RunState, worktree_run: Option<(&str, &str)>) -> Option<String> {
    let (project, item) = worktree_run?;
    let (w, b) = state.worktree()?;
    let (project, item) = (clean(project), clean(item));
    Some(format!(
        "shipmaster: worktree {w} kept for {b}; run the Next line's commands in {w}, not in {project} (there, git stash and git reset act on your own work), then go on with shipmaster run {project} {item} --worktree"
    ))
}

/// `orq run --dry-run` (item 003).
pub fn dry_run(project: &str, item: &str) -> Result<Plan, Refusal> {
    let path = Path::new(project);
    shipmaster_core::dry_run(
        project,
        item,
        &ShipcraftCli::new(path),
        &ItemFiles::new(path),
    )
}

/// Ends the journal's open attempt as interrupted from a thread of its own and waits at most
/// [`JOURNAL_BOUND`] for it: a hung disk cannot hold the exit (item 012 choice 12).
fn end_open_attempt_bounded(journal: Arc<JournalFiles>) {
    let (done, finished) = std::sync::mpsc::channel();
    let writer = std::thread::Builder::new()
        .name("orq-journal".into())
        .spawn(move || {
            journal.end_open_attempt(SystemClock.now());
            let _ = done.send(());
        });
    if writer.is_ok() {
        let _ = finished.recv_timeout(JOURNAL_BOUND);
    }
}

/// What `orq run`'s flags give `run_with_fixes` (items 018 and 020), with the run's cancel
/// (item 081) and the slot notices' sink the entry point passes (item 095).
struct Settings<'a> {
    pack: bool,
    caps: Caps,
    merge_wait: Option<u32>,
    /// The notify program behind the run's cancel (item 096).
    notifier: Option<&'a dyn Notifier>,
    /// With `--queue`: the queue file and its slots (item 026).
    /// Item 145: and the queue file's name of the project, whose answers the run reads.
    queue: Option<(&'a QueueSpec, &'a SlotFiles, &'a str)>,
    /// Item 036: the `ORQ_SESSION` value `shipcraft pr` gets, the one `AgentCli` carries.
    session: &'a str,
    /// Item 049: with `--draft`, the draft session's runner.
    draft: Option<&'a DraftCli>,
    /// Item 055: once set, no git, gh or shipcraft starts (item 081: the run's cancel).
    cancel: &'a Cancel,
    /// Item 026: the slot decorators' notice sink.
    notice: &'a (dyn Fn(&str) + Send + Sync),
    /// Item 096: the merge wait's and the slot waits' clock, woken by the cancel.
    clock: &'a RunClock,
}

/// Item 096: the notify program behind the run's cancel: once it is set, starts nothing.
struct CancelledNotifier<'a> {
    inner: &'a CommandNotifier,
    cancel: &'a Cancel,
}
impl Notifier for CancelledNotifier<'_> {
    fn notify(&self, notice: &Notice) -> Result<(), ToolError> {
        if self.cancel.is_cancelled() {
            return Err(ToolError::Cancelled {
                what: "notify".into(),
                detail: "cancelled".into(),
            });
        }
        self.inner.notify(notice)
    }
}

/// `run_with_fixes` in the checkout `dir`, with today's ports on that path and the shared
/// agent runner and journal; with `pack`, every session gets a context pack read from that
/// checkout and kept by the journal (item 018); the caps, the merge-wait limit and the
/// notifier the flags gave (item 020). With `--queue`, each agent session and each
/// `shipcraft pr` call takes its slots first (item 026).
fn run_item(
    dir: &str,
    item: &str,
    base: &str,
    agents: &AgentCli,
    journal: &JournalFiles,
    settings: &Settings<'_>,
    progress: &mut dyn FnMut(&RunEvent),
) -> Result<ItemRun, Refusal> {
    let path = Path::new(dir);
    let cancel = settings.cancel;
    // Item 055: after the signal, no git, gh or shipcraft starts; item 096: the call returns
    // `Cancelled`.
    let shipcraft = ShipcraftCli::new(path)
        .with_session_markers(&SESSION_MARKERS, settings.session)
        .with_cancel(cancel.clone());
    let items = ItemFiles::new(path);
    let git = GitCli::new(path).with_cancel(cancel.clone());
    let gh = GhCli::new(path).with_cancel(cancel.clone());
    let notice: &dyn Fn(&str) = settings.notice;
    let slot_ports = settings.queue.map(|(spec, slots, _)| {
        SlotPorts::new(
            slots,
            spec.limits(),
            spec.file(),
            &git,
            settings.clock,
            notice,
        )
    });
    let slotted_agents = slot_ports
        .as_ref()
        .map(|slot_ports| SlottedAgents::new(agents, slot_ports));
    let slotted_pr = slot_ports
        .as_ref()
        .map(|slot_ports| SlottedPr::new(&shipcraft, slot_ports));
    let session_runner: &dyn AgentRunner = match &slotted_agents {
        Some(slotted) => slotted,
        None => agents,
    };
    let pr_runner: &dyn ShipcraftPr = match &slotted_pr {
        Some(slotted) => slotted,
        None => &shipcraft,
    };
    let ports = RunPorts::new(
        &shipcraft,
        &shipcraft,
        &shipcraft,
        &items,
        &git,
        &git,
        session_runner,
    );
    // Item 050: under `--queue`, the draft holds a session slot of its own.
    let slotted_draft = match (settings.draft, &slot_ports) {
        (Some(draft), Some(slot_ports)) => Some(SlottedDraft::new(draft, slot_ports)),
        _ => None,
    };
    let draft_runner: Option<&dyn DraftRunner> = match (&slotted_draft, settings.draft) {
        (Some(slotted), _) => Some(slotted),
        (None, Some(draft)) => Some(draft),
        (None, None) => None,
    };
    let mut green = GreenPorts::new(&ports, &git).with_check(&shipcraft);
    if let Some(draft) = draft_runner {
        green = green.with_draft(draft, &git, &shipcraft);
    }
    let pr = PrPorts::new(&green, pr_runner, &gh, settings.clock);
    let journaled = JournalPorts::new(&pr, &git, journal, journal, &SystemClock);
    let resume = ResumePorts::new(&journaled, agents);
    // Item 145: a run with `--queue` carries the answer of its queue file's answers.
    let answers = settings
        .queue
        .map(|(spec, _, project)| (AnswerFiles::new(&spec.folder()), project));
    // Item 037: a GREEN may report a wrong test, and orq runs the repair.
    let mut ports = FixPorts::new(&resume, &shipcraft, &gh, &git)
        .with_github_ci(&shipcraft, &gh)
        .with_actions_runs(&gh)
        .with_actions_rerun(&gh)
        .with_caps(settings.caps)
        .with_repairs(&items, journal, &git, &shipcraft)
        .with_draft_rows(journal);
    if settings.pack {
        ports = ports.with_packs(&items, journal);
    }
    if let Some((store, project)) = &answers {
        ports = ports.with_answers(store, project);
    }
    if let Some(minutes) = settings.merge_wait {
        ports = ports.with_merge_wait(minutes);
    }
    if let Some(notifier) = settings.notifier {
        ports = ports.with_notifier(notifier);
    }
    shipmaster_core::run_with_fixes_events(dir, item, base, SESSION_TIMEOUT, POLL, &ports, progress)
}

/// The `ItemCheckout` port of `orq run --worktree`: `run_with_fixes` in the checkout the core
/// picked. After the cancel, `main` writes and returns: nothing after the inner run may
/// remove the worktree or write a line (item 017); the worktree's git gives `Cancelled`, so
/// the core keeps it (item 096).
struct Checkout<'a> {
    agents: &'a AgentCli,
    journal: &'a JournalFiles,
    settings: &'a Settings<'a>,
}
impl ItemCheckout for Checkout<'_> {
    fn run(&self, run: &CheckoutRun, progress: &mut dyn FnMut(&str)) -> Result<ItemRun, Refusal> {
        self.run_events(run, &mut |event| progress(&event.to_string()))
    }
    fn run_events(
        &self,
        run: &CheckoutRun,
        progress: &mut dyn FnMut(&RunEvent),
    ) -> Result<ItemRun, Refusal> {
        run_item(
            run.dir(),
            run.item(),
            run.base(),
            self.agents,
            self.journal,
            self.settings,
            progress,
        )
    }
}

/// Item 081: how `run_until_cancelled` ended.
pub enum RunEnd {
    /// The run returned and no cancel was set: its result.
    Finished(Result<ItemRun, Refusal>),
    /// The cancel was set: the sessions are stopped and the open attempt ended.
    Interrupted(Interrupted),
}

/// Item 081: what the cancel left to build the interrupted refusal and the worktree-kept line.
pub struct Interrupted {
    handle: RunHandle,
    /// The stopped session and the run state; `None` when a stop panicked.
    picked: Option<(Option<(Phase, &'static str)>, RunState)>,
    /// Item 096: set once the run's thread has returned or the run never ran.
    returned: Arc<AtomicBool>,
}

impl Interrupted {
    /// Item 096: true once the cancelled run has returned or was never run (its item lock
    /// dropped, its run lock released after the `interrupted` row; after a panic, a bug, the
    /// run lock is freed only when this outcome drops), waiting at most `bound`.
    pub fn returned_within(&self, bound: Duration) -> bool {
        let until = Instant::now() + bound;
        loop {
            if self.returned.load(Ordering::SeqCst) {
                return true;
            }
            let now = Instant::now();
            if now >= until {
                return false;
            }
            std::thread::sleep(RETURNED_POLL.min(until - now));
        }
    }

    /// The interrupted refusal for `signal` (repair, else fix, else PR, else the plain one);
    /// `None` when a stop panicked.
    pub fn refusal(&self, signal: &str) -> Option<Refusal> {
        self.picked
            .as_ref()
            .map(|(session, state)| interrupt_refusal(signal, *session, state))
    }

    /// With `--worktree`, while the worktree is kept: the line written before the refusal.
    pub fn worktree_kept(&self) -> Option<String> {
        self.handle.worktree_kept()
    }
}

/// Item 096: the run's clock: sleeps in steps of at most 100 ms, returns at the cancel.
/// Item 162: a sleep lasts at most the test cap `SHIPMASTER_POLL_MS` sets.
pub struct RunClock {
    cancel: Cancel,
}
impl RunClock {
    pub fn new(cancel: Cancel) -> RunClock {
        RunClock { cancel }
    }
}
impl shipmaster_core::Clock for RunClock {
    fn sleep(&self, duration: Duration) {
        let until = Instant::now() + shipmaster_adapter_journal::poll_capped(duration);
        loop {
            if self.cancel.is_cancelled() {
                return;
            }
            let now = Instant::now();
            if now >= until {
                return;
            }
            std::thread::sleep(CLOCK_STEP.min(until - now));
        }
    }
}
