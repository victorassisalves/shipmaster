#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

pub mod events;

use serde_json::Value;
use shipmaster_core::{
    AgentRunner, LiveSession, Phase, Refusal, SessionEnd, SessionProbe, SessionRequest, Tokens,
    ToolError,
};
use shipmaster_platform::{GroupSignal, OpenFlags, links};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The variable every agent session's environment holds (item 029).
/// `orq queue` refuses to run when it is set (item 030).
pub const SESSION_MARKER: &str = "SHIPMASTER_SESSION";
/// Item 125: the name orq set before the rename; every session still gets it, and the
/// guard still refuses when it is set.
pub const LEGACY_SESSION_MARKER: &str = "ORQ_SESSION";
pub const SESSION_MARKERS: [&str; 2] = [SESSION_MARKER, LEGACY_SESSION_MARKER];

/// How long `run` waits for the end of the output after the group's kill.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);
/// How often `run` checks whether the session's process has ended.
const POLL: Duration = Duration::from_millis(10);

/// Starts codex and claude headless. `PermissionMode::Auto` is `-s workspace-write` for codex
/// and `--permission-mode auto` for claude. Tokens as each agent reports them: codex's input
/// includes its cached input; claude's input excludes cache reads and writes.
pub struct AgentCli {
    codex: PathBuf,
    claude: PathBuf,
    /// `None`: orq's own environment, read when a session starts.
    environment: Option<Vec<(OsString, OsString)>>,
    item: Option<String>,
    /// The session this runner runs, and whether `stop_session` was called (item 008).
    state: Mutex<State>,
    /// Item 096: with a cancel, a stopped or cancelled `run` returns `Cancelled`; without
    /// one, a stopped `run` parks.
    cancel: Option<shipmaster_platform::Cancel>,
    /// Item 116: where each session's events go, and whether this is the draft's runner.
    events: Option<events::ItemEvents>,
    draft: bool,
}

/// How long `stop_session` waits after the group's SIGTERM before its SIGKILL.
const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long orq keeps sending SIGKILL to a session's group, after its first, until the group
/// is empty (item 047).
const KILL_WAIT: Duration = Duration::from_secs(3);

/// A session `run` started and has not finished yet.
#[derive(Clone)]
struct Running {
    pgid: u32,
    phase: Phase,
    agent: Agent,
    /// The session's temporary folder (codex's `-o` folder, claude's `CLAUDE_CODE_TMPDIR`
    /// folder), which `stop_session` removes once the group is empty; a stopped `run` may
    /// remove it earlier (item 047).
    output: Option<PathBuf>,
    /// The session file naming this session's group, emptied once the group is gone.
    session_file: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    stopped: bool,
    running: Option<Running>,
}

impl AgentCli {
    /// Item 096: a stopped or cancelled `run` returns `Cancelled` instead of parking.
    pub fn with_cancel(mut self, cancel: shipmaster_platform::Cancel) -> AgentCli {
        self.cancel = Some(cancel);
        self
    }

    /// Item 096: stopped, or given a cancel that is set.
    fn halted(&self, state: &State) -> bool {
        state.stopped || self.cancel.as_ref().is_some_and(|c| c.is_cancelled())
    }

    /// Item 096: a halted `run`'s end: `Cancelled` with a cancel, a park for good without.
    fn halt(&self) -> Result<SessionEnd, ToolError> {
        if self.cancel.is_none() {
            wait_forever();
        }
        Err(ToolError::Cancelled {
            what: "agent session".into(),
            detail: "cancelled".into(),
        })
    }

    /// Marks this runner stopped. If it is running a session: sends SIGTERM to the session's
    /// process group, then SIGKILL to the group after 3 s if anything is left, sent again every
    /// 10 ms until the group is empty, removes the session's temporary folder (codex's `-o`
    /// folder, claude's `CLAUDE_CODE_TMPDIR` folder), and returns the phase and agent ("codex"
    /// or "claude") of that session once the group is empty, or 3 s after the SIGKILL if the
    /// group still holds a process (item 047). Returns `None` at once when no session runs,
    /// and on any call after the first. From the first call on, `run` starts no session and
    /// never returns, or, given `with_cancel`, returns `Cancelled` (item 096).
    pub fn stop_session(&self) -> Option<(Phase, &'static str)> {
        let running = {
            let mut state = self.lock();
            if state.stopped {
                return None;
            }
            state.stopped = true;
            state.running.clone()?
        };
        signal_group(GroupSignal::Term, running.pgid);
        let until = Instant::now() + STOP_GRACE;
        loop {
            if group_is_empty(running.pgid) {
                break;
            }
            if Instant::now() >= until {
                kill_group(running.pgid);
                kill_until_empty(running.pgid, || {
                    kill_group(running.pgid);
                    true
                });
                break;
            }
            std::thread::sleep(POLL);
        }
        if let Some(output) = &running.output {
            let _ = fs::remove_dir_all(output);
        }
        if let Some(path) = &running.session_file {
            empty_session_file(path);
        }
        Some((running.phase, running.agent.name()))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_stopped(&self) -> bool {
        self.lock().stopped
    }

    /// `codex` and `claude`, looked up by orq before the start in the PATH of the child's
    /// environment, skipping empty and relative entries; the child gets that PATH unchanged,
    /// and the bare name as argv[0]. None found, no PATH, or an empty one:
    /// `Missing { program: "codex" }` or `"claude"`. A name found that cannot start is
    /// `Failed { what: "<agent> session", .. }` (item 058). The child gets the variables of
    /// orq's environment that `session_keeps` keeps for its agent (item 044), with
    /// `ORQ_SESSION` set as `with_item` says.
    /// A codex child's TMPDIR is its own folder beside its -o file, and its TMPPREFIX is
    /// <that folder>/zsh, whatever orq's are (item 045).
    /// A claude child's CLAUDE_CODE_TMPDIR is its own 0700 folder orq-c<pid>-<n> in /tmp, removed when the session ends (item 046).
    pub fn new() -> AgentCli {
        Self {
            codex: PathBuf::from("codex"),
            claude: PathBuf::from("claude"),
            environment: None,
            item: None,
            state: Mutex::default(),
            cancel: None,
            events: None,
            draft: false,
        }
    }
    /// Runs these programs. A path with a `/` is made absolute against orq's working
    /// directory at each run (`std::path::absolute`); a name with no `/` is looked up as
    /// `new` does. A path with no file is `Missing { program: <the absolute path> }`; a
    /// file that exists but cannot start is `Failed { what: "<agent> session", .. }`
    /// (item 058).
    pub fn with_programs(codex: &Path, claude: &Path) -> AgentCli {
        Self {
            codex: codex.to_owned(),
            claude: claude.to_owned(),
            environment: None,
            item: None,
            state: Mutex::default(),
            cancel: None,
            events: None,
            draft: false,
        }
    }
    /// The child's base environment is exactly these variables, minus every SHIPCRAFT_* one.
    /// A codex child's TMPDIR and TMPPREFIX are then replaced by its own folder (item 045).
    /// A claude child's CLAUDE_CODE_TMPDIR is then replaced by its own folder (item 046).
    /// Its PATH, if any, is where orq looks up a bare program name; with no PATH, orq finds
    /// none (item 058).
    pub fn with_environment(mut self, vars: &[(&str, &str)]) -> AgentCli {
        self.environment = Some(
            vars.iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
                .collect(),
        );
        self
    }

    /// Item 116: streams normalized session events to the queue item's files.
    pub fn with_events(mut self, events: events::ItemEvents) -> AgentCli {
        self.events = Some(events);
        self
    }

    /// Every session gets `SHIPMASTER_SESSION=<item>` and `ORQ_SESSION=<item>`, replacing the base
    /// environment's values. An empty item, or no call, gives `1`. Later calls replace earlier ones.
    /// Its order with `with_environment` does not matter.
    pub fn with_item(mut self, item: &str) -> AgentCli {
        self.item = Some(item.to_owned());
        self
    }

    /// The child's environment. orq's own environment is filtered by `session_keeps`
    /// (item 044); an explicit one from `with_environment` is kept exactly, minus every
    /// SHIPCRAFT_* one. A codex child's TMPDIR and TMPPREFIX are then replaced by its own
    /// folder `tmp` (given as `tmp`) and `<tmp>/zsh` (item 045). A claude child's
    /// CLAUDE_CODE_TMPDIR is then replaced by its own folder, given as `tmp` (item 046).
    fn child_environment(&self, agent: Agent, tmp: Option<&Path>) -> Vec<(OsString, OsString)> {
        let base = match &self.environment {
            Some(vars) => vars.clone(),
            None => std::env::vars_os()
                .filter(|(name, _)| session_keeps(agent.name(), name))
                .collect(),
        };
        let marker = match self.item.as_deref() {
            Some(item) if !item.is_empty() => item,
            _ => "1",
        };
        let mut vars: Vec<(OsString, OsString)> = base
            .into_iter()
            .filter(|(name, _)| !name.as_encoded_bytes().starts_with(b"SHIPCRAFT_"))
            .filter(|(name, _)| !SESSION_MARKERS.iter().any(|m| name == m))
            .chain(SESSION_MARKERS.map(|m| (OsString::from(m), OsString::from(marker))))
            .collect();
        if let (Agent::Claude, Some(tmp)) = (agent, tmp) {
            vars.retain(|(name, _)| name != CLAUDE_TMP_NAME);
            vars.push((OsString::from(CLAUDE_TMP_NAME), tmp.as_os_str().to_owned()));
        }
        if let (Agent::Codex, Some(tmp)) = (agent, tmp) {
            vars.retain(|(name, _)| name != "TMPDIR" && name != "TMPPREFIX");
            vars.push((OsString::from("TMPDIR"), tmp.as_os_str().to_owned()));
            vars.push((
                OsString::from("TMPPREFIX"),
                tmp.join("zsh").into_os_string(),
            ));
        }
        vars
    }
}
impl Default for AgentCli {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Agent {
    Codex,
    Claude,
}
impl Agent {
    fn name(self) -> &'static str {
        match self {
            Agent::Codex => "codex",
            Agent::Claude => "claude",
        }
    }
}

fn refused(what: &str, why: &str, next: &str) -> ToolError {
    ToolError::Refused(Refusal::new("shipmaster", what, why, next))
}

fn failed(agent: Agent, detail: String) -> ToolError {
    ToolError::Failed {
        what: format!("{} session", agent.name()),
        detail,
    }
}

/// A program orq resolved before the start (item 058).
struct Resolved {
    /// The absolute path orq spawns.
    path: PathBuf,
    /// Found on PATH by its bare name, which stays the child's argv[0].
    bare: bool,
}

/// Why a program could not be resolved.
enum Unresolved {
    /// No `/`, and nothing to start: an empty name, `.`, `..`, or no PATH entry holds it.
    Missing,
    /// `std::path::absolute` failed (orq's working directory cannot be read).
    Absolute(std::io::Error),
}

/// Resolves a program to an absolute path (spec-06 point 6, item 058). A program with a `/` is
/// made absolute against orq's working directory. A bare name is looked up in `path` (the
/// child's PATH), skipping empty and relative entries: the first executable regular file, else
/// the first entry where the name exists, else `Missing`. Uses nothing of `AgentCli`.
fn resolve_program(program: &Path, path: Option<&OsStr>) -> Result<Resolved, Unresolved> {
    let text = program.as_os_str().as_encoded_bytes();
    if text.contains(&b'/') {
        return std::path::absolute(program)
            .map(|path| Resolved { path, bare: false })
            .map_err(Unresolved::Absolute);
    }
    if text.is_empty() || text == b"." || text == b".." {
        return Err(Unresolved::Missing);
    }
    let Some(path) = path.filter(|path| !path.is_empty()) else {
        return Err(Unresolved::Missing);
    };
    let mut existing = None;
    for entry in std::env::split_paths(path) {
        if entry.as_os_str().is_empty() || !entry.is_absolute() {
            continue;
        }
        let candidate = entry.join(program);
        let Ok(metadata) = fs::metadata(&candidate) else {
            continue;
        };
        if metadata.is_file() && shipmaster_platform::is_executable(&metadata) {
            return Ok(Resolved {
                path: candidate,
                bare: true,
            });
        }
        if existing.is_none() {
            existing = Some(candidate);
        }
    }
    existing
        .map(|path| Resolved { path, bare: true })
        .ok_or(Unresolved::Missing)
}

/// A role's model or effort, unless it is absent or blank.
fn option(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.trim().is_empty())
}

/// Parks the calling thread for good: a stopped runner's `run` never returns (item 008 choice 6),
/// unless it was given a cancel (item 096).
fn wait_forever() -> ! {
    loop {
        std::thread::park();
    }
}

impl AgentRunner for AgentCli {
    fn run(&self, request: &SessionRequest) -> Result<SessionEnd, ToolError> {
        if self.halted(&self.lock()) {
            return self.halt();
        }
        let result = self.run_session(request);
        let mut state = self.lock();
        if state.stopped {
            drop(state);
            return self.halt();
        }
        state.running = None;
        result
    }
}

impl AgentCli {
    fn run_session(&self, request: &SessionRequest) -> Result<SessionEnd, ToolError> {
        let role = request.role();
        let agent = match role.agent.as_str() {
            "codex" => Agent::Codex,
            "claude" => Agent::Claude,
            other => {
                return Err(refused(
                    &format!("unknown agent {other}"),
                    "shipmaster starts only the agents codex and claude, matched exactly",
                    "set the role's agent in .shipcraft.toml [roles] to codex or claude, then run again",
                ));
            }
        };
        if request.timeout().is_zero() {
            return Err(refused(
                "session timeout is zero",
                "a session with no time to run would be killed as it starts",
                "give the session a timeout longer than zero, then run again",
            ));
        }
        let prompt = request.prompt();
        if prompt.is_empty() || prompt.starts_with('-') || !prompt.contains(char::is_whitespace) {
            return Err(refused(
                &format!(
                    "the prompt cannot be passed to {} as an argument",
                    agent.name()
                ),
                "the prompt is the last argument, and an empty prompt, one that starts with `-` or one with no whitespace could be read as a flag or a subcommand",
                "build the prompt with the phase prompt composer, then run again",
            ));
        }
        let given = request.dir();
        let dir = match fs::canonicalize(given) {
            Ok(dir) if dir.is_dir() => dir,
            Ok(_) => {
                return Err(failed(
                    agent,
                    format!("{} is not a directory", given.display()),
                ));
            }
            Err(error) => {
                return Err(failed(
                    agent,
                    format!("cannot use the directory {}: {error}", given.display()),
                ));
            }
        };

        let program = match agent {
            Agent::Codex => &self.codex,
            Agent::Claude => &self.claude,
        };
        // Resolved before anything is created: a program not found starts nothing (item 058).
        let child_vars = self.child_environment(agent, None);
        // The last PATH wins, as it does in `Command::envs`, so the lookup sees the child's.
        let child_path = child_vars
            .iter()
            .rfind(|(name, _)| name == "PATH")
            .map(|(_, value)| value.as_os_str());
        let resolved = match resolve_program(program, child_path) {
            Ok(resolved) => resolved,
            Err(Unresolved::Missing) => {
                return Err(ToolError::Missing {
                    program: program.to_string_lossy().into_owned(),
                });
            }
            Err(Unresolved::Absolute(error)) => {
                return Err(failed(
                    agent,
                    format!("cannot resolve {}: {error}", program.display()),
                ));
            }
        };

        let output_dir = match agent {
            Agent::Codex => Some(OutputDir::create().map_err(|error| {
                failed(
                    agent,
                    format!("cannot create a temporary directory for codex's -o file: {error}"),
                )
            })?),
            Agent::Claude => None,
        };
        let claude_tmp = match agent {
            Agent::Codex => None,
            Agent::Claude => Some(ClaudeTmp::create().map_err(|error| {
                failed(
                    agent,
                    format!("cannot create claude's temporary directory under /tmp: {error}"),
                )
            })?),
        };
        let session_tmp: Option<PathBuf> = match (&output_dir, &claude_tmp) {
            (Some(out), _) => Some(out.tmp()),
            (None, Some(tmp)) => Some(tmp.path.clone()),
            (None, None) => None,
        };
        let args = arguments(agent, request, &dir, output_dir.as_ref());
        // Prepared before the spawn: a failure here starts no process (item 013 choice 8).
        let session_file = match request.session_dir() {
            Some(git_dir) => Some(SessionFile::prepare(git_dir)?),
            None => None,
        };

        let environment = self.child_environment(agent, session_tmp.as_deref());
        if let Some(events) = &self.events {
            events.prepare();
        }
        let mut command = Command::new(&resolved.path);
        let arg0 = if resolved.bare {
            shipmaster_platform::set_arg0(&mut command, program.as_os_str())
        } else {
            Ok(())
        };
        command
            .args(&args)
            .current_dir(&dir)
            .env_clear()
            .envs(environment.iter().map(|(name, value)| (name, value)))
            .stdin(if request.input().is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // An error here takes the spawn's error path, as a failed spawn does.
        let prepared = arg0.and_then(|()| shipmaster_platform::own_group(&mut command));
        // The check and the spawn share one locked step, so a session never starts unseen.
        let mut state = self.lock();
        if self.halted(&state) {
            drop(state);
            drop(output_dir);
            drop(claude_tmp);
            return self.halt();
        }
        let started = Instant::now();
        let spawned = prepared.and_then(|()| command.spawn());
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                if let Some(file) = session_file {
                    file.discard();
                }
                let path = &resolved.path;
                if error.kind() == ErrorKind::NotFound {
                    if fs::metadata(path).is_err() {
                        return Err(ToolError::Missing {
                            program: path.to_string_lossy().into_owned(),
                        });
                    }
                    return Err(failed(
                        agent,
                        format!(
                            "cannot start {}: {error}; the file exists, so its #! interpreter or its loader may be missing",
                            path.display()
                        ),
                    ));
                }
                return Err(failed(
                    agent,
                    format!("cannot start {}: {error}", path.display()),
                ));
            }
        };
        // Item 145: with an input, a thread of its own writes the prompt, an empty line and the
        // input, then closes the pipe; nothing waits for it, so a child that never reads is
        // judged by its exit or its timeout.
        if let (Some(input), Some(mut stdin)) = (request.input(), child.stdin.take()) {
            let text = format!("{}\n\n{input}", request.prompt());
            std::thread::spawn(move || {
                use std::io::Write as _;
                let _ = stdin.write_all(text.as_bytes());
            });
        }
        let pgid = child.id();
        let recorded = session_file.map(|file| file.record(pgid, request.phase()));
        state.running = Some(Running {
            pgid,
            phase: request.phase(),
            agent,
            output: output_dir
                .as_ref()
                .map(|out| out.path.clone())
                .or_else(|| claude_tmp.as_ref().map(|tmp| tmp.path.clone())),
            session_file: match &recorded {
                Some(Ok(path)) => Some(path.clone()),
                _ => None,
            },
        });
        drop(state);
        if let Some(Err(detail)) = recorded {
            // A session this process started: killed and reaped, never left unseen.
            kill_group(pgid);
            let _ = child.wait();
            kill_until_empty(pgid, || {
                kill_group(pgid);
                true
            });
            drop(output_dir);
            drop(claude_tmp);
            return Ok(SessionEnd::new(None, false).with_error(&format!("session file: {detail}")));
        }
        let session_file = recorded.and_then(Result::ok);
        let events = self.events.as_ref().and_then(|events| {
            let role = if self.draft {
                "draft"
            } else {
                request.phase().name()
            };
            let secrets = environment
                .iter()
                .filter(|(name, _)| name.to_str().is_some_and(events::secret_name))
                .filter_map(|(_, value)| value.to_str().map(str::to_owned))
                .collect();
            events.start(role, agent.name(), option(&request.role().model), secrets)
        });
        let deadline = started.checked_add(request.timeout());
        let session = self.supervise(child, deadline, events.clone());
        let finish = |result: &'static str| {
            if let Some(events) = &events {
                events.end(if self.halted(&self.lock()) {
                    "interrupted"
                } else {
                    result
                });
            }
        };
        // Once stopped, `stop_session` empties the file when the whole group is gone.
        if let Some(path) = session_file.as_ref().filter(|_| !self.is_stopped()) {
            empty_session_file(path);
        }
        if let Some(line) = sandbox_refused(agent, &session) {
            finish("refused");
            drop(claude_tmp);
            return Err(sandbox_failed(&line));
        }
        if let Some(line) = rejected_flag(agent, &session) {
            finish("refused");
            drop(output_dir);
            drop(claude_tmp);
            return Err(flag_rejected(agent, &line));
        }

        let end = match agent {
            Agent::Codex => {
                let message = output_dir
                    .as_ref()
                    .and_then(|out| fs::read(out.file()).ok())
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
                read_codex(&session, message.as_deref())
            }
            Agent::Claude => read_claude(&session),
        };
        let ok = end.exit_code() == Some(0) && end.error().is_none() && !end.timed_out();
        finish(if ok { "ok" } else { "failed" });
        drop(output_dir);
        drop(claude_tmp);
        Ok(end)
    }
}

/// The session file of a git dir and its temporary file (item 013 choice 8).
struct SessionFile {
    path: PathBuf,
    tmp: PathBuf,
    file: File,
}
impl SessionFile {
    /// Creates `<git dir>/orq` when missing and creates (or truncates) the temporary file.
    fn prepare(git_dir: &Path) -> Result<SessionFile, ToolError> {
        let dir = git_dir.join("orq");
        let path = dir.join("session.json");
        let tmp = dir.join("session.json.tmp");
        let refused = |e: links::Refused| ToolError::Failed {
            what: "session file".into(),
            detail: e.detail(&format!("cannot write {}", path.display())),
        };
        links::folders(git_dir, "orq").map_err(refused)?;
        let file = links::open(
            OpenOptions::new().write(true).create(true).truncate(true),
            git_dir,
            "orq/session.json.tmp",
            OpenFlags::default(),
        )
        .map_err(refused)?;
        Ok(SessionFile { path, tmp, file })
    }

    /// Writes the session's line to the temporary file and renames it over the session file,
    /// so a reader never sees half a line. `Ok`: the session file's path; `Err`: the detail.
    fn record(mut self, pgid: u32, phase: Phase) -> Result<PathBuf, String> {
        let line = format!(
            "{{\"v\":1,\"pgid\":{pgid},\"phase\":\"{}\"}}\n",
            phase.name()
        );
        let written = self
            .file
            .write_all(line.as_bytes())
            .and_then(|()| self.file.sync_data())
            .and_then(|()| fs::rename(&self.tmp, &self.path));
        match written {
            Ok(()) => Ok(self.path),
            Err(error) => {
                let _ = fs::remove_file(&self.tmp);
                Err(format!("cannot write {}: {error}", self.path.display()))
            }
        }
    }

    /// The spawn failed: the temporary file goes, and the session file is left as it was.
    fn discard(self) {
        let _ = fs::remove_file(&self.tmp);
    }
}

/// Empties a session file once its session ended; an error is ignored. Item 068: a link on
/// its folder or on the file itself is left as it is, never written through.
fn empty_session_file(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let (Some(root), Some(folder)) = (dir.parent(), dir.file_name()) else {
        return;
    };
    if fs::symlink_metadata(dir).map_or(true, |meta| meta.file_type().is_symlink()) {
        return;
    }
    let leaf = Path::new(folder).join(name);
    let Some(leaf) = leaf.to_str() else {
        return;
    };
    if let Ok(file) = links::open(
        OpenOptions::new().write(true),
        root,
        leaf,
        OpenFlags::default(),
    ) {
        let _ = file.set_len(0);
    }
}

/// The process group a session file names, when it is exactly the line orq writes.
fn session_line(bytes: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
    if text.contains(['\n', '\r']) {
        return None;
    }
    let Ok(Value::Object(line)) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    let phase = line.get("phase").and_then(Value::as_str)?;
    let pgid = line.get("pgid").and_then(Value::as_u64)?;
    let fits = line.len() == 3
        && line.get("v").and_then(Value::as_u64) == Some(1)
        && Phase::parse(phase).is_some();
    // A group id below 2 is never probed: `kill -0 -- -1` would test every process.
    let pgid = u32::try_from(pgid)
        .ok()
        .filter(|p| (2..=i32::MAX as u32).contains(p))?;
    fits.then_some(pgid)
}

impl SessionProbe for AgentCli {
    /// Reads `<git dir>/orq/session.json` and probes the group it names with
    /// `/bin/kill -s 0 -- -<pgid>`, which sends no signal.
    fn running(&self, git_dir: &Path) -> Result<Option<LiveSession>, ToolError> {
        let path = git_dir.join("orq").join("session.json");
        let shown = path.display().to_string();
        let failed = |detail: String| ToolError::Failed {
            what: "session file".into(),
            detail,
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(format!("cannot read {shown}: {error}"))),
        };
        if bytes.is_empty() {
            return Ok(None);
        }
        let pgid = session_line(&bytes).ok_or_else(|| {
            failed(format!(
                "cannot read {shown}: not a session line shipmaster wrote; empty it once no shipmaster session runs"
            ))
        })?;
        match group_kill(GroupSignal::Probe, pgid) {
            Ok(status) if status.success() => Ok(Some(LiveSession::new(pgid, &shown))),
            Ok(_) => Ok(None),
            Err(error) => Err(failed(format!("cannot run /bin/kill: {error}"))),
        }
    }
}

/// Item 044: codex's entries after `-o <file>`. They hold whatever the user's or a project's
/// `config.toml` says: no user config or rules, no network or extra writable roots for the
/// model's commands, no `/tmp` (item 045), only the allowlist's names in their environment, no account features.
const CODEX_CUTS: [&str; 24] = [
    "--ignore-user-config",
    "--ignore-rules",
    "-c",
    "sandbox_workspace_write.network_access=false",
    "-c",
    "sandbox_workspace_write.writable_roots=[]",
    "-c",
    "sandbox_workspace_write.exclude_slash_tmp=true",
    "-c",
    r#"shell_environment_policy.include_only=["PATH","HOME","USER","LOGNAME","SHELL","TMPDIR","TMPPREFIX","TERM","LANG","TZ","XDG_CONFIG_HOME","GIT_CEILING_DIRECTORIES","GIT_TERMINAL_PROMPT","CARGO_HOME","RUSTUP_HOME","RUSTUP_TOOLCHAIN","LC_*","SHIPMASTER_*","ORQ_*"]"#,
    "--disable",
    "apps",
    "--disable",
    "plugins",
    "--disable",
    "remote_plugin",
    "--disable",
    "browser_use",
    "--disable",
    "browser_use_external",
    "--disable",
    "in_app_browser",
    "--disable",
    "computer_use",
];

/// Item 044: the settings every claude session gets, written by hand so the keys keep this order.
/// Item 046: the last key turns on claude's sandbox for Bash commands, with no network domain,
/// no unsandboxed command and no exempt command, and claude refuses to start without it.
const CLAUDE_SETTINGS: &str = r#"{"permissions":{"deny":["Bash(git push:*)","Bash(gh:*)","Bash(shipcraft pr:*)","Bash(shipcraft merge:*)","Bash(shipcraft red:*)","Bash(shipmaster:*)","Bash(orq:*)","WebFetch","WebSearch","SendMessage","ListAgents","RemoteTrigger","CronCreate","PushNotification"]},"disableAllHooks":true,"disableClaudeAiConnectors":true,"sandbox":{"enabled":true,"failIfUnavailable":true,"autoAllowBashIfSandboxed":false,"allowUnsandboxedCommands":false,"excludedCommands":[],"network":{"allowedDomains":[],"strictAllowlist":true}}}"#;

/// Item 044: claude's entries after the model and effort: project settings only, no MCP
/// server, no Chrome bridge, and `CLAUDE_SETTINGS`.
const CLAUDE_CUTS: [&str; 6] = [
    "--setting-sources",
    "project",
    "--strict-mcp-config",
    "--no-chrome",
    "--settings",
    CLAUDE_SETTINGS,
];

/// The argv after the program name.
fn arguments(
    agent: Agent,
    request: &SessionRequest,
    dir: &Path,
    output: Option<&OutputDir>,
) -> Vec<OsString> {
    let role = request.role();
    let mut args: Vec<OsString> = Vec::new();
    let mut push = |arg: &OsStr| args.push(arg.to_owned());
    match agent {
        Agent::Codex => {
            push("exec".as_ref());
            if let Some(model) = option(&role.model) {
                push("-m".as_ref());
                push(model.as_ref());
            }
            if let Some(effort) = option(&role.effort) {
                push("-c".as_ref());
                push(format!("model_reasoning_effort={effort}").as_ref());
            }
            for arg in ["-s", "workspace-write", "-C"] {
                push(arg.as_ref());
            }
            push(dir.as_os_str());
            push("--json".as_ref());
            push("-o".as_ref());
            if let Some(output) = output {
                push(output.file().as_os_str());
            }
            for arg in CODEX_CUTS {
                push(arg.as_ref());
            }
        }
        Agent::Claude => {
            for arg in [
                "-p",
                "--permission-mode",
                "auto",
                "--output-format",
                "stream-json",
                "--verbose",
            ] {
                push(arg.as_ref());
            }
            if let Some(model) = option(&role.model) {
                push("--model".as_ref());
                push(model.as_ref());
            }
            if let Some(effort) = option(&role.effort) {
                push("--effort".as_ref());
                push(effort.as_ref());
            }
            for arg in CLAUDE_CUTS {
                push(arg.as_ref());
            }
        }
    }
    // Item 145: with an input, the whole prompt goes by standard input; codex reads it for `-`.
    match (request.input(), agent) {
        (None, _) => push(request.prompt().as_ref()),
        (Some(_), Agent::Codex) => push("-".as_ref()),
        (Some(_), Agent::Claude) => {}
    }
    args
}

/// A new directory under the system temporary directory for codex's `-o` file and, in `tmp`,
/// the session's TMPDIR (item 045), removed on drop.
/// Its path is absolute: a relative TMPDIR is read against orq's current directory at session
/// start, since codex runs in the request's directory and would read a relative path there.
struct OutputDir {
    path: PathBuf,
}
impl OutputDir {
    fn create() -> std::io::Result<OutputDir> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::path::absolute(std::env::temp_dir())?;
        loop {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_nanos());
            let path = base.join(format!(
                "orq-codex-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    // Resolve symlinks and `..` in the base so the path codex gets is canonical.
                    let path = fs::canonicalize(&path).unwrap_or(path);
                    let output = OutputDir { path };
                    // A failure here drops `output`, which removes the folder.
                    fs::create_dir(output.tmp())?;
                    return Ok(output);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }
    fn file(&self) -> PathBuf {
        self.path.join("last-message.txt")
    }
    fn tmp(&self) -> PathBuf {
        self.path.join("tmp")
    }
}
impl Drop for OutputDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The variable naming claude's temporary folder (item 046).
const CLAUDE_TMP_NAME: &str = "CLAUDE_CODE_TMPDIR";

/// A claude session's own 0700 folder `orq-c<pid>-<n>` directly in the canonical `/tmp`,
/// short enough for claude to use it (item 046), removed on drop.
/// Creating one also removes the empty `orq-c<pid>-<n>` folders in `/tmp` of pids that no
/// longer exist (item 047).
struct ClaudeTmp {
    path: PathBuf,
}
impl ClaudeTmp {
    fn create() -> std::io::Result<ClaudeTmp> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = shipmaster_platform::short_temp_dir()?;
        let mut collision = None;
        for _ in 0..100 {
            let path = base.join(format!(
                "orq-c{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match shipmaster_platform::create_private_dir(&path) {
                Ok(()) => {
                    let tmp = ClaudeTmp { path };
                    // A failure here drops `tmp`, which removes the folder.
                    shipmaster_platform::make_private_dir(&tmp.path)?;
                    sweep_stale(&base, &tmp.path);
                    return Ok(tmp);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => collision = Some(error),
                Err(error) => return Err(error),
            }
        }
        Err(collision.unwrap_or_else(|| ErrorKind::AlreadyExists.into()))
    }
}
impl Drop for ClaudeTmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Removes from `base` every empty folder named `orq-c<pid>-<n>` (as `ClaudeTmp` writes it),
/// owned by `own`'s owner, whose pid names no process: the folders an orq killed with SIGKILL
/// leaves (item 047). A folder with anything in it, a link, and every failure are left alone.
fn sweep_stale(base: &Path, own: &Path) {
    let Ok(uid) = fs::symlink_metadata(own).and_then(|meta| shipmaster_platform::owner(&meta))
    else {
        return;
    };
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(stale_pid) else {
            continue;
        };
        if pid == 0 || pid > i32::MAX as u32 || pid == std::process::id() {
            continue;
        }
        let path = entry.path();
        let owned_dir = fs::symlink_metadata(&path).is_ok_and(|meta| {
            meta.file_type().is_dir()
                && shipmaster_platform::owner(&meta).is_ok_and(|owner| owner == uid)
        });
        if !owned_dir {
            continue;
        }
        let empty = fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none());
        if empty && shipmaster_platform::no_such_process(pid) {
            let _ = fs::remove_dir(&path);
        }
    }
}

/// The pid of a name that is exactly `orq-c<pid>-<n>`, both numbers in decimal with no
/// leading zero.
fn stale_pid(name: &str) -> Option<u32> {
    fn exact<T: std::str::FromStr + ToString>(text: &str) -> Option<T> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let number: T = text.parse().ok()?;
        (number.to_string() == text).then_some(number)
    }
    let (pid, n) = name.strip_prefix("orq-c")?.split_once('-')?;
    exact::<u64>(n)?;
    exact::<u32>(pid)
}

/// What a session printed and how it ended.
struct Session {
    status: Option<ExitStatus>,
    timed_out: bool,
    stdout: String,
    stderr: String,
}

/// Reads a pipe to its end on its own thread, into a buffer the caller can take at any time.
struct Drain {
    buffer: Arc<Mutex<Vec<u8>>>,
    done: Receiver<()>,
}
impl Drain {
    /// Item 116: hands each complete line, and a last one with no newline, to `events`.
    fn start(
        mut pipe: impl Read + Send + 'static,
        events: Option<Arc<events::SessionEvents>>,
    ) -> Drain {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let (sender, done) = mpsc::channel();
        let shared = Arc::clone(&buffer);
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            let mut pending: Vec<u8> = Vec::new();
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        match shared.lock() {
                            Ok(mut buffer) => buffer.extend_from_slice(&chunk[..n]),
                            Err(_) => break,
                        }
                        if let Some(events) = &events {
                            let mut from = pending.len();
                            pending.extend_from_slice(&chunk[..n]);
                            while let Some(at) = pending[from..].iter().position(|b| *b == b'\n') {
                                events.line(&pending[..from + at]);
                                pending.drain(..=from + at);
                                from = 0;
                            }
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if let Some(events) = events.filter(|_| !pending.is_empty()) {
                events.line(&pending);
            }
            let _ = sender.send(());
        });
        Drain { buffer, done }
    }
    /// Waits for the end of the output until `until`, then returns what was read.
    fn finish(self, until: Instant) -> String {
        let _ = self
            .done
            .recv_timeout(until.saturating_duration_since(Instant::now()));
        let bytes = match self.buffer.lock() {
            Ok(buffer) => buffer.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn drain(
    pipe: Option<impl Read + Send + 'static>,
    events: Option<Arc<events::SessionEvents>>,
) -> Option<Drain> {
    pipe.map(|pipe| Drain::start(pipe, events))
}

/// The signal number of SIGKILL, the same on every POSIX system.
const SIGKILL: i32 = 9;

/// Kills the whole process group with SIGKILL, once, ignoring any failure.
fn kill_group(pgid: u32) {
    signal_group(GroupSignal::Kill, pgid);
}

/// `/bin/kill -s <signal> -- -<pgid>` with no standard streams, through the support layer;
/// its result.
fn group_kill(signal: GroupSignal, pgid: u32) -> std::io::Result<ExitStatus> {
    shipmaster_platform::signal_group(signal, pgid)
}

/// Sends `signal` to the whole process group, once, ignoring any failure.
fn signal_group(signal: GroupSignal, pgid: u32) {
    let _ = group_kill(signal, pgid);
}

/// The group is empty (or holds only an unreaped leader on macOS) when the probe ran and
/// failed; a probe that cannot be started counts as "not empty".
fn group_is_empty(pgid: u32) -> bool {
    group_kill(GroupSignal::Probe, pgid).is_ok_and(|status| !status.success())
}

/// After a SIGKILL to the group: probes it every 10 ms and calls `kill` while it is not empty,
/// for at most `KILL_WAIT`, so a member forked while the first kill went out dies too
/// (item 047). Stops at once when `kill` says it sent nothing.
fn kill_until_empty(pgid: u32, kill: impl Fn() -> bool) {
    let until = Instant::now() + KILL_WAIT;
    while !group_is_empty(pgid) && Instant::now() < until {
        if !kill() {
            return;
        }
        std::thread::sleep(POLL);
    }
}

impl AgentCli {
    /// Kills the session's group unless the runner was stopped, in the same locked step, so
    /// a group that `stop_session` is stopping keeps its whole grace (item 008 choice 5).
    fn kill_group_unless_stopped(&self, pgid: u32) -> bool {
        let state = self.lock();
        if state.stopped {
            return false;
        }
        kill_group(pgid);
        true
    }

    /// Waits for the session's end or its deadline, reading both pipes meanwhile, then kills
    /// what remains of its process group. The session timed out only when the deadline passed,
    /// orq sent the kill, and the process ended by SIGKILL; an end with an exit code, or by
    /// another signal, is never a timeout. Once the runner is stopped, it sends no kill and
    /// only reaps the leader. After its SIGKILL it sends SIGKILL again until the group is
    /// empty, for at most 3 s, unless the runner is stopped (item 047).
    fn supervise(
        &self,
        mut child: Child,
        deadline: Option<Instant>,
        events: Option<Arc<events::SessionEvents>>,
    ) -> Session {
        let pgid = child.id();
        let stdout: Option<Drain> = drain(child.stdout.take(), events);
        let stderr: Option<Drain> = drain(child.stderr.take(), None);
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.kill_group_unless_stopped(pgid);
                    break Some(status);
                }
                Ok(None) => {}
                Err(_) => {
                    self.kill_group_unless_stopped(pgid);
                    break child.wait().ok();
                }
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline)
                && self.kill_group_unless_stopped(pgid)
            {
                let status = child.wait().ok();
                // The session may have exited by itself between `try_wait` and the kill's
                // delivery: only an end by SIGKILL is the timeout's doing.
                timed_out = status.is_some_and(|status| {
                    shipmaster_platform::exit_signal(&status) == Some(SIGKILL)
                });
                break status;
            }
            std::thread::sleep(POLL);
        };
        if !self.is_stopped() {
            kill_until_empty(pgid, || self.kill_group_unless_stopped(pgid));
        }
        let until = Instant::now() + OUTPUT_GRACE;
        Session {
            status,
            timed_out,
            stdout: stdout.map(|d| d.finish(until)).unwrap_or_default(),
            stderr: stderr.map(|d| d.finish(until)).unwrap_or_default(),
        }
    }
}

/// An unsigned count, or 0 when missing or not an unsigned integer.
fn count(object: Option<&Value>, key: &str) -> u64 {
    object
        .and_then(|object| object.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// The error for output that cannot be read, with the last non-blank line of stderr.
fn unreadable(agent: Agent, reason: &str, stderr: &str) -> String {
    let mut error = format!("{} output cannot be read: {reason}", agent.name());
    if let Some(line) = stderr.lines().rev().find(|line| !line.trim().is_empty()) {
        error.push_str("; stderr: ");
        error.push_str(line.trim());
    }
    error
}

fn base_end(session: &Session) -> SessionEnd {
    SessionEnd::new(
        session.status.and_then(|status| status.code()),
        session.timed_out,
    )
}

enum Turn {
    Completed,
    Failed(String),
}

fn read_codex(session: &Session, message: Option<&str>) -> SessionEnd {
    let mut tokens = Tokens::default();
    let mut last_turn = None;
    let mut thread = None;
    for line in session.stdout.lines() {
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match event.get("type").and_then(Value::as_str) {
            // The session id: the first thread.started with a non-empty id (item 012 choice 11).
            Some("thread.started") if thread.is_none() => {
                thread = event
                    .get("thread_id")
                    .and_then(Value::as_str)
                    .filter(|id| !id.trim().is_empty())
                    .map(str::to_owned);
            }
            Some("turn.completed") => {
                let usage = event.get("usage");
                tokens = Tokens::new(
                    count(usage, "input_tokens"),
                    count(usage, "cached_input_tokens"),
                    count(usage, "cache_write_input_tokens"),
                    count(usage, "output_tokens"),
                    count(usage, "reasoning_output_tokens"),
                );
                last_turn = Some(Turn::Completed);
            }
            Some("turn.failed") => {
                let message = event
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or("codex reported turn.failed with no message");
                last_turn = Some(Turn::Failed(message.to_owned()));
            }
            _ => {}
        }
    }
    let mut end = base_end(session).with_tokens(tokens);
    if let Some(thread) = thread {
        end = end.with_session_id(&thread);
    }
    match last_turn {
        Some(Turn::Failed(error)) => end = end.with_error(&error),
        Some(Turn::Completed) => {}
        None if session.timed_out => {}
        None => {
            end = end.with_error(&unreadable(
                Agent::Codex,
                "no turn.completed or turn.failed event on standard output",
                &session.stderr,
            ));
        }
    }
    if let Some(message) = message {
        end = end.with_final_message(message);
    }
    end
}

/// Item 116: the one line of a stream-json output that is an object of type `result`.
fn stream_result(stdout: &str) -> Option<serde_json::Map<String, Value>> {
    let mut results = stdout
        .lines()
        .filter_map(|line| match serde_json::from_str(line) {
            Ok(Value::Object(object))
                if object.get("type").and_then(Value::as_str) == Some("result") =>
            {
                Some(object)
            }
            _ => None,
        });
    let result = results.next()?;
    results.next().is_none().then_some(result)
}

fn read_claude(session: &Session) -> SessionEnd {
    let end = base_end(session);
    let parsed = serde_json::from_str::<Value>(&session.stdout);
    let streamed = parsed
        .as_ref()
        .err()
        .and_then(|_| stream_result(&session.stdout));
    let result = match (parsed, streamed) {
        (_, Some(result)) => result,
        (Ok(Value::Object(result)), None)
            if result.get("type").and_then(Value::as_str) == Some("result") =>
        {
            result
        }
        _ if session.timed_out => return end,
        (Ok(_), None) => {
            return end.with_error(&unreadable(
                Agent::Claude,
                "standard output is not one JSON object of type result",
                &session.stderr,
            ));
        }
        (Err(error), None) => {
            return end.with_error(&unreadable(
                Agent::Claude,
                &format!("standard output is not one JSON object ({error})"),
                &session.stderr,
            ));
        }
    };
    let usage = result.get("usage");
    let thinking = usage.and_then(|usage| usage.get("output_tokens_details"));
    let mut end = end.with_tokens(Tokens::new(
        count(usage, "input_tokens"),
        count(usage, "cache_read_input_tokens"),
        count(usage, "cache_creation_input_tokens"),
        count(usage, "output_tokens"),
        count(thinking, "thinking_tokens"),
    ));
    if let Some(cost) = result.get("total_cost_usd").and_then(Value::as_f64) {
        end = end.with_cost_usd(cost);
    }
    if let Some(id) = result.get("session_id").and_then(Value::as_str) {
        end = end.with_session_id(id);
    }
    let text = result.get("result").and_then(Value::as_str);
    if result.get("is_error").and_then(Value::as_bool) == Some(true) {
        let error = text
            .filter(|text| !text.trim().is_empty())
            .unwrap_or("claude reported is_error with no result");
        end.with_error(error)
    } else {
        match text {
            Some(text) => end.with_final_message(text),
            None => end,
        }
    }
}

mod children;
pub use children::ChildProcesses;

/// The names every session keeps, compared exactly (item 044 choice 7).
const KEPT_NAMES: [&str; 15] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TMPDIR",
    "TERM",
    "LANG",
    "TZ",
    "XDG_CONFIG_HOME",
    "GIT_CEILING_DIRECTORIES",
    "GIT_TERMINAL_PROMPT",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
];
/// The prefixes every session keeps.
const KEPT_PREFIXES: [&str; 3] = ["LC_", "SHIPMASTER_", "ORQ_"];
/// The login variables only codex keeps.
const CODEX_LOGIN: [&str; 2] = ["CODEX_HOME", "OPENAI_API_KEY"];
/// The login variables only claude keeps.
const CLAUDE_LOGIN: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CONFIG_DIR",
];

/// Item 044: whether a session of `agent` ("codex" or "claude"; any other name keeps only
/// the common names) keeps the variable `name` of orq's own environment.
pub fn session_keeps(agent: &str, name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    // Item 161 (ADR-018 decision 8): the data folder a person or a test set stays out.
    if name == "SHIPMASTER_HOME" {
        return false;
    }
    let login: &[&str] = match agent {
        "codex" => &CODEX_LOGIN,
        "claude" => &CLAUDE_LOGIN,
        _ => &[],
    };
    KEPT_NAMES.contains(&name)
        || KEPT_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || login.contains(&name)
}

/// The names in a stderr line that show the agent rejected one of orq's flags (item 044
/// choice 9). The `-c` keys are not among them: codex ignores an unknown key.
fn flag_names(agent: Agent) -> &'static [&'static str] {
    match agent {
        Agent::Codex => &[
            "--ignore-user-config",
            "--ignore-rules",
            "--disable",
            "Unknown feature flag",
        ],
        Agent::Claude => &[
            "--setting-sources",
            "--strict-mcp-config",
            "--no-chrome",
            "--settings",
        ],
    }
}

/// The first stderr line naming one of the agent's flags, when the session did not time out,
/// exited with a code other than 0, and printed nothing but whitespace on stdout: the agent
/// rejected a flag orq gives it, and no session ran.
fn rejected_flag(agent: Agent, session: &Session) -> Option<String> {
    let code = session.status.and_then(|status| status.code());
    if session.timed_out || code.is_none_or(|code| code == 0) || !session.stdout.trim().is_empty() {
        return None;
    }
    let names = flag_names(agent);
    session
        .stderr
        .lines()
        .find(|line| names.iter().any(|name| line.contains(name)))
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_owned()
        })
}

/// The first stderr line saying claude's sandbox cannot start, under `rejected_flag`'s
/// conditions: claude refused to start without the sandbox orq asks for (item 046).
/// Codex never gets this check: its sandbox is its own.
fn sandbox_refused(agent: Agent, session: &Session) -> Option<String> {
    let code = session.status.and_then(|status| status.code());
    if agent != Agent::Claude
        || session.timed_out
        || code.is_none_or(|code| code == 0)
        || !session.stdout.trim().is_empty()
    {
        return None;
    }
    session
        .stderr
        .lines()
        .find(|line| line.contains("sandbox required but unavailable"))
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_owned()
        })
}

/// The port failure for claude refusing to start without its sandbox (item 046).
fn sandbox_failed(line: &str) -> ToolError {
    ToolError::Failed {
        what: "claude sandbox".into(),
        detail: format!(
            "claude cannot start its sandbox: {line}; shipmaster starts claude only with its sandbox on: run shipmaster outside any other sandbox, on macOS or on Linux with bubblewrap and socat"
        ),
    }
}

/// The port failure for a rejected flag (item 044).
fn flag_rejected(agent: Agent, line: &str) -> ToolError {
    let help = match agent {
        Agent::Codex => "codex exec --help",
        Agent::Claude => "claude --help",
    };
    let name = agent.name();
    ToolError::Failed {
        what: format!("{name} session flags"),
        detail: format!(
            "{name} rejected a flag shipmaster gives it: {line}; check that {help} lists that flag, and update {name} if it does not"
        ),
    }
}

/// Item 049: the draft session's runner, beside the RED. It runs its own `AgentCli` on a
/// thread of its own, so `start` returns at once. `Send + Sync`: the run handle holds it, and
/// the run use case's cancel branch stops it (item 081).
pub struct DraftCli {
    agents: std::sync::Arc<AgentCli>,
    state: Mutex<DraftState>,
}

/// The started session's thread, and whether `stop` ran.
#[derive(Default)]
struct DraftState {
    stopped: bool,
    thread: Option<std::thread::JoinHandle<Result<SessionEnd, ToolError>>>,
}

fn draft_failed(detail: &str) -> ToolError {
    ToolError::Failed {
        what: "draft session".into(),
        detail: detail.into(),
    }
}

impl DraftCli {
    pub fn new(mut agents: AgentCli) -> DraftCli {
        agents.draft = true;
        Self {
            agents: std::sync::Arc::new(agents),
            state: Mutex::new(DraftState::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, DraftState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl shipmaster_core::DraftRunner for DraftCli {
    /// Item 050: `SessionProbe::running` of its own `AgentCli`.
    fn live_at(
        &self,
        session_dir: &Path,
    ) -> Result<Option<shipmaster_core::LiveSession>, ToolError> {
        SessionProbe::running(&*self.agents, session_dir)
    }

    fn start(&self, request: &SessionRequest) -> Result<(), ToolError> {
        let mut state = self.lock();
        if state.stopped {
            return Err(draft_failed("stopped"));
        }
        if state.thread.is_some() {
            return Err(draft_failed("a draft session is already started"));
        }
        let agents = std::sync::Arc::clone(&self.agents);
        let request = request.clone();
        let thread = std::thread::Builder::new()
            .name("orq-draft".into())
            .spawn(move || agents.run(&request))
            .map_err(|e| draft_failed(&format!("cannot start a thread: {e}")))?;
        state.thread = Some(thread);
        Ok(())
    }

    fn wait(&self) -> Result<SessionEnd, ToolError> {
        let thread = {
            let mut state = self.lock();
            if state.stopped {
                return Err(draft_failed("stopped"));
            }
            state
                .thread
                .take()
                .ok_or_else(|| draft_failed("no draft session was started"))?
        };
        thread
            .join()
            .unwrap_or_else(|_| Err(draft_failed("the draft session's thread panicked")))
    }

    fn stop(&self) {
        self.lock().stopped = true;
        // Never joins the thread: after `stop_session`, its `run` never returns.
        self.agents.stop_session();
    }
}
