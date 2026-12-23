//! Adapter: reads a project's Shipcraft state, `.shipcraft.toml [roles]` and the
//! text of `shipcraft status`, behind the core's `ShipcraftRead` port (ADR-003).
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

use shipmaster_core::{ProjectStatus, Refusal, Role, Roles, ShipcraftRead, ToolError};
use shipmaster_platform::Cancel;
use shipmaster_platform::runner::{
    self, Ended, LONG_DEADLINE, Limits, SHORT_DEADLINE, deadline_detail,
};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

mod check_output;

/// Item 159: how long a long-class call whose child ended by SIGINT, SIGTERM or SIGHUP waits
/// for the run's cancel before it reads that end as the child's own failure.
pub const SIGNAL_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

const CONFIG: &str = ".shipcraft.toml";
const STATUS: &str = "shipcraft status";

pub struct ShipcraftCli {
    project: PathBuf,
    program: PathBuf,
    temp_dir: Option<PathBuf>,
    markers: Vec<(String, String)>,
    /// Item 055: once set, no shipcraft starts (item 081: a cancel, `with_stop`'s or
    /// `with_cancel`'s).
    stop: Option<Cancel>,
    /// Item 096: `with_cancel`'s cancelled call returns `Cancelled`; `with_stop`'s parks.
    returns: bool,
    /// Item 078: the deadline of `status` and `report --json`.
    short: Duration,
    /// Item 078: the deadline of `red` (with `--fix` or `--redo`), `check` and `pr`.
    long: Duration,
}
impl ShipcraftCli {
    /// Item 078: `red` (with `--fix` or `--redo`), `check` and `pr` get `long` and no cancel;
    /// `status` and `report --json` `short` and the stop flag as their cancel (choice 7).
    pub fn with_deadlines(self, short: Duration, long: Duration) -> ShipcraftCli {
        Self {
            short,
            long,
            ..self
        }
    }

    /// Item 078: runs `command` through the runner, stdin `/dev/null`: a `long` call gets the
    /// long deadline and no cancel, any other the short one and the stop flag. A deadline is
    /// `TimedOut`; a stop during a short call ends as `gate` does.
    fn output(&self, command: &mut Command, what: &str, long: bool) -> Result<Output, ToolError> {
        let limits = if long {
            Limits {
                deadline: self.long,
                cancel: None,
            }
        } else {
            Limits {
                deadline: self.short,
                cancel: self.stop.as_ref().map(Cancel::flag),
            }
        };
        match runner::run(command, None, limits) {
            Ok(Ended::Exited(output)) if long && self.cancel_follows(&output) => {
                Err(self.cancelled(what))
            }
            Ok(Ended::Exited(output)) => Ok(output),
            Ok(Ended::DeadlinePassed { stdout, stderr }) => Err(ToolError::TimedOut {
                what: what.into(),
                detail: deadline_detail(limits.deadline, &stdout, &stderr),
            }),
            Ok(Ended::Cancelled) => Err(self.cancelled(what)),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(ToolError::Missing {
                program: self.program.to_string_lossy().into_owned(),
            }),
            Err(e) => Err(failed(
                what,
                format!("cannot run {}: {e}", self.program.display()),
            )),
        }
    }

    /// Item 159: a child ended by SIGHUP, SIGINT or SIGTERM may have got a group signal the
    /// run has not read yet: with a cancel, waits up to [`SIGNAL_GRACE`] for it, reading it
    /// every 10 ms from at once. Any other end, or no cancel, is read at once.
    fn cancel_follows(&self, output: &Output) -> bool {
        const WATCHED: [i32; 3] = [1, 2, 15];
        let Some(cancel) = &self.stop else {
            return false;
        };
        if !shipmaster_platform::exit_signal(&output.status).is_some_and(|s| WATCHED.contains(&s)) {
            return false;
        }
        let start = std::time::Instant::now();
        loop {
            if cancel.is_cancelled() {
                return true;
            }
            if start.elapsed() >= SIGNAL_GRACE {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Item 055: once `stop` is set, every call that would start shipcraft parks the calling
    /// thread for good instead, and no shipcraft starts; a stopped `pr` writes no body. The
    /// flag is read at each call. Only for a process that ends after a cancel (orq run); a
    /// caller that lives on passes `with_cancel`.
    pub fn with_stop(self, stop: &'static AtomicBool) -> ShipcraftCli {
        Self {
            stop: Some(Cancel::watching(stop)),
            returns: false,
            ..self
        }
    }

    /// Item 081: `with_stop` over a cancel of the caller's; item 096: a cancelled call
    /// returns `Cancelled` instead of parking.
    pub fn with_cancel(self, cancel: Cancel) -> ShipcraftCli {
        Self {
            stop: Some(cancel),
            returns: true,
            ..self
        }
    }

    /// Item 055: once the stop flag is set, no shipcraft starts.
    fn gate(&self, what: &str) -> Result<(), ToolError> {
        if self.stop.as_ref().is_some_and(Cancel::is_cancelled) {
            return Err(self.cancelled(what));
        }
        Ok(())
    }

    /// Item 096: a cancelled call's error; parks for good under `with_stop`.
    fn cancelled(&self, what: &str) -> ToolError {
        if !self.returns {
            loop {
                std::thread::park();
            }
        }
        ToolError::Cancelled {
            what: what.into(),
            detail: "cancelled".into(),
        }
    }

    /// Item 125: `shipcraft pr` runs with `<name>=<value>` for each of `names` in its
    /// environment, replacing inherited values; an empty value gives `1`. `status`, `red`,
    /// `red --redo` and `check` get none of them. A later call replaces an earlier one.
    pub fn with_session_markers(self, names: &[&str], value: &str) -> ShipcraftCli {
        let value = if value.is_empty() { "1" } else { value };
        Self {
            markers: names
                .iter()
                .map(|name| ((*name).to_owned(), value.to_owned()))
                .collect(),
            ..self
        }
    }

    /// Item 036: `with_session_markers` with the one name `name`.
    pub fn with_session_marker(self, name: &str, value: &str) -> ShipcraftCli {
        self.with_session_markers(&[name], value)
    }

    /// Runs `shipcraft` from PATH; a missing one is `Missing { program: "shipcraft" }`.
    pub fn new(project: &Path) -> ShipcraftCli {
        Self::with_program(project, Path::new("shipcraft"))
    }
    /// Runs that program; a missing one is `Missing { program: <that path> }`.
    pub fn with_program(project: &Path, program: &Path) -> ShipcraftCli {
        Self {
            project: project.to_owned(),
            program: program.to_owned(),
            temp_dir: None,
            markers: Vec::new(),
            stop: None,
            returns: false,
            short: SHORT_DEADLINE,
            long: LONG_DEADLINE,
        }
    }
    /// The body's folder goes under `dir` instead of `std::env::temp_dir()`.
    /// The same rules apply: made absolute, canonicalized, refused inside the project.
    pub fn with_temp_dir(self, dir: &Path) -> ShipcraftCli {
        Self {
            temp_dir: Some(dir.to_owned()),
            ..self
        }
    }
}

fn config_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: CONFIG.into(),
        detail: detail.into(),
    }
}

fn status_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: STATUS.into(),
        detail: detail.into(),
    }
}

fn role(name: &str, value: &toml::Value) -> Result<Role, ToolError> {
    let text = |key: &str, value: Option<&toml::Value>| match value {
        None => Ok(None),
        Some(toml::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(config_failed(format!(
            "[roles] {name}.{key} must be a string"
        ))),
    };
    match value {
        toml::Value::String(agent) => Ok(Role {
            agent: agent.clone(),
            model: None,
            effort: None,
        }),
        toml::Value::Table(table) => Ok(Role {
            agent: text("agent", table.get("agent"))?.ok_or_else(|| {
                config_failed(format!("[roles] {name} is a table without `agent`"))
            })?,
            model: text("model", table.get("model"))?,
            effort: text("effort", table.get("effort"))?,
        }),
        _ => Err(config_failed(format!(
            "[roles] {name} must be a string or a table with `agent`"
        ))),
    }
}

fn parse_roles(text: &str) -> Result<Roles, ToolError> {
    let doc: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| config_failed(e.to_string().trim_end().to_owned()))?;
    let Some(roles) = doc.get("roles") else {
        return Ok(Roles::default());
    };
    let toml::Value::Table(roles) = roles else {
        return Err(config_failed("[roles] must be a table"));
    };
    let get = |name: &str| roles.get(name).map(|value| role(name, value)).transpose();
    Ok(Roles {
        red: get("red")?,
        green: get("green")?,
        review: get("review")?,
    })
}

fn parse_status(stdout: &str) -> Result<ProjectStatus, ToolError> {
    let mut branch = None;
    let mut locks = None;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("shipcraft: branch ") {
            branch.get_or_insert(rest.trim());
        } else if let Some(rest) = line.strip_prefix("shipcraft: open locks: ") {
            locks.get_or_insert(rest.trim());
        }
    }
    let branch = branch.ok_or_else(|| status_failed("no `shipcraft: branch` line on stdout"))?;
    let locks = locks.ok_or_else(|| status_failed("no `shipcraft: open locks:` line on stdout"))?;
    let paths: Vec<&str> = if locks == "none" {
        Vec::new()
    } else {
        locks.split(", ").map(str::trim).collect()
    };
    Ok(ProjectStatus::new(branch, &paths))
}

/// The refusal on stderr, from its `<by> refused:` line to the end.
fn refusal(stderr: &str) -> Option<Refusal> {
    let mut start = 0;
    for line in stderr.split_inclusive('\n') {
        if line.starts_with("shipcraft refused: ") {
            return Refusal::verbatim(&stderr[start..]);
        }
        start += line.len();
    }
    None
}

impl ShipcraftRead for ShipcraftCli {
    fn roles(&self) -> Result<Option<Roles>, ToolError> {
        let path = self.project.join(CONFIG);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Ok(None);
            }
            Err(e) => {
                return Err(config_failed(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
            }
        };
        parse_roles(&text).map(Some)
    }

    fn status(&self) -> Result<ProjectStatus, ToolError> {
        if !self.project.is_dir() {
            return Err(status_failed(format!(
                "{} is not a directory",
                self.project.display()
            )));
        }
        self.gate(STATUS)?;
        let output = self.output(
            Command::new(&self.program)
                .arg("status")
                .current_dir(&self.project),
            STATUS,
            false,
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => parse_status(&stdout),
            Some(1) => match refusal(&stderr) {
                Some(refusal) => Err(ToolError::Refused(refusal)),
                None => Err(status_failed(format!(
                    "exited with 1 without a refusal; stderr: {}",
                    stderr.trim_end()
                ))),
            },
            Some(code) => Err(status_failed(format!(
                "exited with {code}; stderr: {}",
                stderr.trim_end()
            ))),
            None => Err(status_failed(format!(
                "ended by a signal; stderr: {}",
                stderr.trim_end()
            ))),
        }
    }
}

impl shipmaster_core::ShipcraftBriefs for ShipcraftCli {
    fn brief(&self, phase: shipmaster_core::Phase) -> Result<Option<String>, ToolError> {
        let name = format!(".shipcraft/briefs/{}.md", phase.name());
        match std::fs::read_to_string(self.project.join(&name)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ToolError::Failed {
                what: name,
                detail: e.to_string(),
            }),
        }
    }
}

const RED: &str = "shipcraft red";

fn failed(what: &str, detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: what.into(),
        detail: detail.into(),
    }
}

/// The lock path of stdout's `RED locked at <path>: …` line.
fn locked_path(stdout: &str) -> Option<&str> {
    stdout.lines().find_map(|line| {
        let (_, rest) = line.split_once("RED locked at ")?;
        let path = rest.split_once(": ")?.0.trim();
        (!path.is_empty()).then_some(path)
    })
}

impl ShipcraftCli {
    /// `shipcraft red` with `args`, stdin closed, no session marker; its errors name `what`.
    fn run_red(&self, args: &[String], what: &str) -> Result<String, ToolError> {
        if !self.project.is_dir() {
            return Err(failed(
                what,
                format!("{} is not a directory", self.project.display()),
            ));
        }
        self.gate(what)?;
        let output = self.output(
            Command::new(&self.program)
                .arg("red")
                .args(args)
                .current_dir(&self.project),
            what,
            true,
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => locked_path(&stdout).map(str::to_owned).ok_or_else(|| {
                failed(
                    what,
                    format!(
                        "exited with 0 without a `RED locked at` line; stdout: {}",
                        stdout.trim_end()
                    ),
                )
            }),
            Some(1) => match refusal(&stderr) {
                Some(refusal) => Err(ToolError::Refused(refusal)),
                None => Err(failed(
                    what,
                    format!(
                        "exited with 1 without a refusal; stderr: {}",
                        stderr.trim_end()
                    ),
                )),
            },
            Some(code) => Err(failed(
                what,
                format!("exited with {code}; stderr: {}", stderr.trim_end()),
            )),
            None => Err(failed(
                what,
                format!("ended by a signal; stderr: {}", stderr.trim_end()),
            )),
        }
    }
}

impl shipmaster_core::ShipcraftRed for ShipcraftCli {
    fn red(&self) -> Result<String, ToolError> {
        self.run_red(&[], RED)
    }
    /// Item 040: `shipcraft red` with `fix.red_args()`, each its own argument.
    fn red_fix(&self, fix: &shipmaster_core::ShippedFix) -> Result<String, ToolError> {
        self.run_red(&fix.red_args(), "shipcraft red --fix")
    }
}

const PR: &str = "shipcraft pr";

fn pr_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: PR.into(),
        detail: detail.into(),
    }
}

/// How a failed `shipcraft pr` ended: `exit <code>` or `ended by a signal`, then the last
/// line of stderr that is not blank (stdout's when stderr has none), as `shipmaster-adapter-git`
/// says it.
fn ended(output: &std::process::Output) -> String {
    let how = match output.status.code() {
        Some(code) => format!("exit {code}"),
        None => "ended by a signal".to_owned(),
    };
    let last = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_owned)
    };
    match last(&output.stderr).or_else(|| last(&output.stdout)) {
        Some(line) => format!("{how}: {line}"),
        None => how,
    }
}

/// A new folder of its own under `base`, which must lie outside `project`. The base is
/// made absolute against orq's current directory, then canonicalized, so the folder
/// returned is absolute and names the same place from the project's directory.
fn body_folder(base: &Path, project: &Path) -> Result<PathBuf, ToolError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let cannot = |e: &dyn std::fmt::Display| {
        pr_failed(format!(
            "cannot create a folder for the PR body under {}: {e}",
            base.display()
        ))
    };
    let base = std::path::absolute(base)
        .and_then(std::fs::canonicalize)
        .map_err(|e| cannot(&e))?;
    let project = std::fs::canonicalize(project).map_err(|e| {
        pr_failed(format!(
            "cannot resolve the project {}: {e}",
            project.display()
        ))
    })?;
    if base.starts_with(&project) {
        return Err(pr_failed(format!(
            "the temporary folder {} is inside the project {}; set TMPDIR to a folder outside it",
            base.display(),
            project.display()
        )));
    }
    let pid = std::process::id();
    let mut last = None;
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = base.join(format!("orq-pr-body-{pid}-{n}-{nanos}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(cannot(&e)),
        }
    }
    Err(cannot(&last.map_or_else(String::new, |e| e.to_string())))
}

impl ShipcraftCli {
    /// Runs `shipcraft pr` with the body at `body`, and reads how it ended.
    fn run_pr(&self, title: &str, body: &Path) -> Result<(), ToolError> {
        let mut command = Command::new(&self.program);
        command
            .arg("pr")
            .arg("--title")
            .arg(title)
            .arg("--body")
            .arg(body)
            .current_dir(&self.project);
        for (name, value) in &self.markers {
            command.env(name, value);
        }
        let output = self.output(&mut command, PR, true)?;
        if output.status.success() {
            return Ok(());
        }
        if output.status.code() == Some(1) {
            // The stream was not measured (item 009 fact 7): stderr first, then stdout.
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(refusal) = refusal(&stderr).or_else(|| refusal(&stdout)) {
                return Err(ToolError::Refused(refusal));
            }
        }
        Err(pr_failed(ended(&output)))
    }
}

impl shipmaster_core::ShipcraftPr for ShipcraftCli {
    fn pr(&self, title: &str, body: &str) -> Result<(), ToolError> {
        if !self.project.is_dir() {
            return Err(pr_failed(format!(
                "{} is not a directory",
                self.project.display()
            )));
        }
        self.gate(PR)?;
        let base = match &self.temp_dir {
            Some(dir) => dir.clone(),
            None => std::env::temp_dir(),
        };
        let folder = body_folder(&base, &self.project)?;
        let file = folder.join("pr-body.md");
        let result = match std::fs::write(&file, body) {
            Ok(()) => self.run_pr(title, &file),
            Err(e) => Err(pr_failed(format!(
                "cannot write the PR body {}: {e}",
                file.display()
            ))),
        };
        // `shipcraft pr` has ended: nothing reads the body any more.
        let _ = std::fs::remove_dir_all(&folder);
        result
    }
}

/// Item 015: what a fix round reads of Shipcraft. `ci_record` reads Shipcraft's private run
/// record and its CI log's time; `protected` reads `.shipcraft.toml` (item 015 choices 5 and 8,
/// this item's reading of ADR-003).
const RUNS: &str = "shipcraft runs";
const FIX_CONFIG: &str = "shipcraft config";

fn fix_config_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: FIX_CONFIG.into(),
        detail: detail.into(),
    }
}

/// The glob characters orq does not read (item 015 choice 8).
const UNREAD: [char; 5] = ['?', '[', ']', '{', '}'];

/// One path segment against one glob segment: `*` matches any run of characters (dot files
/// included); every other character matches itself.
fn segment_matches(glob: &[u8], text: &[u8]) -> bool {
    match glob.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| segment_matches(rest, &text[skip..])),
        Some((byte, rest)) => text
            .split_first()
            .is_some_and(|(first, tail)| first == byte && segment_matches(rest, tail)),
    }
}

/// A path against a glob, both split on `/`: `**` matches zero or more segments.
fn glob_matches(glob: &[&str], path: &[&str]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| glob_matches(rest, &path[skip..])),
        Some((segment, rest)) => path.split_first().is_some_and(|(first, tail)| {
            segment_matches(segment.as_bytes(), first.as_bytes()) && glob_matches(rest, tail)
        }),
    }
}

/// `test_command` or `check` as tokens; missing is none, and `{junit}` is no token.
fn tokens(doc: &toml::Table, key: &str) -> Result<Vec<String>, ToolError> {
    match doc.get(key) {
        None => Ok(vec![]),
        Some(toml::Value::String(text)) => Ok(text
            .split_whitespace()
            .filter(|token| *token != "{junit}")
            .map(|token| {
                // Item 016 choice 3: Shipcraft runs `./x.sh` as the file `x.sh`.
                let mut token = token;
                while let Some(rest) = token.strip_prefix("./") {
                    token = rest;
                }
                token
            })
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
            .collect()),
        Some(_) => Err(fix_config_failed(format!("{key} is not a string"))),
    }
}

impl shipmaster_core::ShipcraftFix for ShipcraftCli {
    fn ci_record(
        &self,
        git_dir: &Path,
        common_dir: &Path,
        branch: &str,
        head: &shipmaster_core::Sha,
    ) -> Result<Option<shipmaster_core::CiRecord>, ToolError> {
        use serde_json::Value;
        let path = common_dir.join("shipcraft").join("runs.jsonl");
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(ToolError::Failed {
                    what: RUNS.into(),
                    detail: format!("cannot read {}: {e}", path.display()),
                });
            }
        };
        // The last CI row of the branch: every worktree appends to the same file.
        let row = bytes
            .split(|byte| *byte == b'\n')
            .filter_map(|line| match serde_json::from_slice::<Value>(line) {
                Ok(Value::Object(row)) => Some(row),
                _ => None,
            })
            .rfind(|row| {
                row.get("layer").and_then(Value::as_str) == Some("ci")
                    && row.get("branch").and_then(Value::as_str) == Some(branch)
            });
        let Some(row) = row else {
            return Ok(None);
        };
        let at_head = row
            .get("commit")
            .and_then(Value::as_str)
            .and_then(shipmaster_core::Sha::parse)
            .is_some_and(|commit| commit == *head);
        let failed_run = row
            .get("result")
            .and_then(Value::as_str)
            .is_some_and(|result| result != "passed");
        let Some(at) = row.get("at").and_then(Value::as_f64) else {
            return Ok(None);
        };
        if !at_head || !failed_run {
            return Ok(None);
        }
        // The log ties to the row only when it is not newer than the row (choice 5).
        let log = git_dir.join("shipcraft").join("output").join("ci.log");
        let written = std::fs::metadata(&log)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
        let Some(written) = written else {
            return Ok(None);
        };
        if written.as_secs() as f64 > at + 2.0 {
            return Ok(None);
        }
        let text = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or_default();
        let failed: Vec<&str> = match row.get("failed") {
            Some(Value::Array(cases)) => cases.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        Ok(Some(shipmaster_core::CiRecord::new(
            text("code"),
            text("reason"),
            &failed,
            &log.display().to_string(),
        )))
    }

    fn protected(&self, paths: &[String]) -> Result<Vec<String>, ToolError> {
        let path = self.project.join(CONFIG);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| fix_config_failed(format!("cannot read {}: {e}", path.display())))?;
        let doc: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| fix_config_failed(e.to_string().trim_end().to_owned()))?;
        let globs = match doc.get("test_globs") {
            None => return Err(fix_config_failed("no test_globs")),
            Some(toml::Value::Array(globs)) if globs.is_empty() => {
                return Err(fix_config_failed("test_globs is empty"));
            }
            Some(toml::Value::Array(globs)) => globs
                .iter()
                .map(|glob| {
                    glob.as_str().ok_or_else(|| {
                        fix_config_failed("test_globs holds a value that is not a string")
                    })
                })
                .collect::<Result<Vec<&str>, ToolError>>()?,
            Some(_) => return Err(fix_config_failed("test_globs is not an array of strings")),
        };
        for glob in &globs {
            if glob.contains(UNREAD) {
                return Err(fix_config_failed(format!(
                    "test glob {glob} uses a pattern shipmaster does not read"
                )));
            }
        }
        let mut named = tokens(&doc, "test_command")?;
        named.extend(tokens(&doc, "check")?);
        let globs: Vec<Vec<&str>> = globs.iter().map(|glob| glob.split('/').collect()).collect();
        Ok(paths
            .iter()
            .filter(|path| {
                let parts: Vec<&str> = path.split('/').collect();
                named.iter().any(|token| token == *path)
                    || globs.iter().any(|glob| glob_matches(glob, &parts))
            })
            .cloned()
            .collect())
    }
}

const REDO: &str = "shipcraft red --redo";

fn redo_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: REDO.into(),
        detail: detail.into(),
    }
}

/// The lock path of a `RED redone at <path>: …` line.
fn redone_path(stdout: &str) -> Option<&str> {
    stdout.lines().find_map(|line| {
        let (_, rest) = line.split_once("RED redone at ")?;
        let path = rest.split_once(": ")?.0.trim();
        (!path.is_empty()).then_some(path)
    })
}

/// Item 037: `shipcraft red --redo` in the project, stdin closed, no session marker, its
/// exits worded as `red()` words them.
impl shipmaster_core::ShipcraftRedo for ShipcraftCli {
    fn redo(&self) -> Result<Option<String>, ToolError> {
        if !self.project.is_dir() {
            return Err(redo_failed(format!(
                "{} is not a directory",
                self.project.display()
            )));
        }
        self.gate(REDO)?;
        let output = self.output(
            Command::new(&self.program)
                .args(["red", "--redo"])
                .current_dir(&self.project),
            REDO,
            true,
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => {
                if let Some(path) = redone_path(&stdout) {
                    Ok(Some(path.to_owned()))
                } else if stdout.lines().any(|line| line.contains("RED unchanged: ")) {
                    Ok(None)
                } else {
                    Err(redo_failed(format!(
                        "exited with 0 without a RED redone or RED unchanged line; stdout: {}",
                        stdout.trim()
                    )))
                }
            }
            Some(1) => match refusal(&stderr) {
                Some(refusal) => Err(ToolError::Refused(refusal)),
                None => Err(redo_failed(format!(
                    "exited with 1 without a refusal; stderr: {}",
                    stderr.trim()
                ))),
            },
            Some(code) => Err(redo_failed(format!(
                "exited with {code}; stderr: {}",
                stderr.trim_end()
            ))),
            None => Err(redo_failed(format!(
                "ended by a signal; stderr: {}",
                stderr.trim_end()
            ))),
        }
    }
}

const REPORT: &str = "shipcraft report";

fn report_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: REPORT.into(),
        detail: detail.into(),
    }
}

/// An integer from 0 to `u64::MAX`; a float or a negative number is not one.
fn uint(value: &serde_json::Value) -> Option<u64> {
    value.as_u64()
}

fn uint32(value: &serde_json::Value) -> Option<u32> {
    u32::try_from(value.as_u64()?).ok()
}

/// A bool or null; `None` when the value is neither.
fn opt_bool(value: &serde_json::Value) -> Option<Option<bool>> {
    if value.is_null() {
        Some(None)
    } else {
        value.as_bool().map(Some)
    }
}

/// An integer from 0 to `u64::MAX` or null; `None` when the value is neither.
fn opt_uint(value: &serde_json::Value) -> Option<Option<u64>> {
    if value.is_null() {
        Some(None)
    } else {
        uint(value).map(Some)
    }
}

fn strings(value: &serde_json::Value) -> Option<Vec<&str>> {
    value
        .as_array()?
        .iter()
        .map(serde_json::Value::as_str)
        .collect()
}

/// A `lock` line with every key orq reads, each with its type.
fn lock_line(
    line: &serde_json::Map<String, serde_json::Value>,
) -> Option<shipmaster_core::LockDelivery> {
    let lock = line.get("lock")?.as_str().filter(|l| !l.is_empty())?;
    let change_kind = line.get("change_kind")?.as_str()?;
    let state = line.get("state")?.as_str()?;
    let redos = uint32(line.get("redos")?)?;
    let reviews = line.get("reviews")?.as_object()?;
    let passed = uint32(reviews.get("passed")?)?;
    let refused = uint32(reviews.get("refused")?)?;
    let error = uint32(reviews.get("error")?)?;
    let approved = opt_bool(line.get("first_review_approved")?)?;
    let release = line.get("fixes_release")?;
    let release = if release.is_null() {
        None
    } else {
        Some(release.as_str()?)
    };
    let red_to_merge = opt_uint(line.get("red_to_merge")?)?;
    let unobserved = strings(line.get("unobserved")?)?;
    let mut row = shipmaster_core::LockDelivery::new(lock, change_kind, state)
        .with_redos(redos)
        .with_reviews(passed, refused, error)
        .with_unobserved(&unobserved);
    if let Some(release) = release {
        row = row.with_fixes_release(release);
    }
    if let Some(approved) = approved {
        row = row.with_first_review_approved(approved);
    }
    if let Some(secs) = red_to_merge {
        row = row.with_red_to_merge(secs);
    }
    // Item 054: optional; anything but a non-negative integer is unknown, never a skip.
    if let Some(secs) = line
        .get("merge_at")
        .and_then(uint)
        .filter(|s| *s <= MAX_MERGE_AT)
    {
        row = row.with_merge_at(secs);
    }
    if let Some(secs) = line.get("waiting").and_then(uint) {
        row = row.with_waiting(secs);
    }
    Some(row)
}

/// The last second `Timestamp` writes (9999-12-31T23:59:59Z).
const MAX_MERGE_AT: u64 = 253_402_300_799;

/// A `merged_pr` line with every key orq reads, each with its type.
fn pr_line(
    line: &serde_json::Map<String, serde_json::Value>,
) -> Option<shipmaster_core::PrDelivery> {
    let pr = uint(line.get("pr")?)?;
    let locks = strings(line.get("locks")?)?;
    let rounds = uint32(line.get("rounds")?)?;
    let changes_requested = uint32(line.get("changes_requested")?)?;
    let approved = opt_bool(line.get("first_round_approved")?)?;
    let red_to_merge = opt_uint(line.get("red_to_merge")?)?;
    let mut row = shipmaster_core::PrDelivery::new(pr, &locks, rounds, changes_requested);
    if let Some(approved) = approved {
        row = row.with_first_round_approved(approved);
    }
    if let Some(secs) = red_to_merge {
        row = row.with_red_to_merge(secs);
    }
    Some(row)
}

/// `shipcraft report --json`'s stdout, read as item 041's Behavior says.
fn parse_report(stdout: &str) -> Result<shipmaster_core::DeliveryRead, ToolError> {
    let mut lines = stdout.split('\n');
    let meta = serde_json::from_str::<serde_json::Value>(lines.next().unwrap_or_default())
        .ok()
        .and_then(|v| match v {
            serde_json::Value::Object(map) => Some(map),
            _ => None,
        })
        .filter(|map| map.get("kind").and_then(serde_json::Value::as_str) == Some("meta"))
        .ok_or_else(|| report_failed("its first line is not a meta line"))?;
    if let Some(version) = meta.get("version")
        && version.as_u64() != Some(1)
    {
        return Err(report_failed(format!(
            "its meta line has version {version}; this shipmaster reads lines with no version or version 1"
        )));
    }
    if meta.get("first_at").is_some_and(serde_json::Value::is_null) {
        return Err(report_failed(
            "its meta line's first_at is null: shipcraft recorded no run on this machine, so its redos and review counts were not observed",
        ));
    }
    let mut locks: Vec<shipmaster_core::LockDelivery> = vec![];
    let mut prs: Vec<shipmaster_core::PrDelivery> = vec![];
    let mut skipped: Vec<u64> = vec![];
    let (mut first_lock, mut first_pr): (Option<u64>, Option<u64>) = (None, None);
    for (number, line) in (2u64..).zip(lines) {
        if line.is_empty() {
            continue;
        }
        let Some(map) = serde_json::from_str::<serde_json::Value>(line)
            .ok()
            .and_then(|v| match v {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            })
        else {
            skipped.push(number);
            continue;
        };
        let Some(kind) = map.get("kind").and_then(serde_json::Value::as_str) else {
            skipped.push(number);
            continue;
        };
        match kind {
            "lock" => {
                first_lock.get_or_insert(number);
                match lock_line(&map) {
                    Some(row) if !locks.iter().any(|l| l.lock() == row.lock()) => locks.push(row),
                    _ => skipped.push(number),
                }
            }
            "merged_pr" => {
                first_pr.get_or_insert(number);
                match pr_line(&map) {
                    Some(row) if !prs.iter().any(|p| p.pr() == row.pr()) => prs.push(row),
                    _ => skipped.push(number),
                }
            }
            _ => {}
        }
    }
    if let Some(n) = first_lock
        && locks.is_empty()
    {
        return Err(report_failed(format!(
            "shipmaster reads none of its lock lines; the first is line {n}"
        )));
    }
    if let Some(n) = first_pr
        && prs.is_empty()
    {
        return Err(report_failed(format!(
            "shipmaster reads none of its merged_pr lines; the first is line {n}"
        )));
    }
    Ok(shipmaster_core::DeliveryRead::new(locks, prs, skipped))
}

/// Item 041: `shipcraft report --json` in the project, read only; nothing runs without a
/// `.shipcraft.toml`.
impl shipmaster_core::ShipcraftReport for ShipcraftCli {
    fn delivery(&self) -> Result<Option<shipmaster_core::DeliveryRead>, ToolError> {
        let path = self.project.join(CONFIG);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                return Err(config_failed(format!("{} is not a file", path.display())));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(config_failed(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
            }
        }
        self.gate(REPORT)?;
        let output = self.output(
            Command::new(&self.program)
                .args(["report", "--json"])
                .current_dir(&self.project),
            REPORT,
            false,
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => parse_report(&stdout).map(Some),
            Some(1) => match refusal(&stderr) {
                Some(refusal) => Err(ToolError::Refused(refusal)),
                None => Err(report_failed(format!(
                    "exited with 1 without a refusal; stderr: {}",
                    stderr.trim_end()
                ))),
            },
            Some(code) => Err(report_failed(format!(
                "exited with {code}; stderr: {}",
                stderr.trim_end()
            ))),
            None => Err(report_failed(format!(
                "ended by a signal; stderr: {}",
                stderr.trim_end()
            ))),
        }
    }
}

const CHECK: &str = "shipcraft check";

fn check_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: CHECK.into(),
        detail: detail.into(),
    }
}

/// Item 048: the first line of `shipcraft check`'s standard output that gives a verdict.
fn lock_check(stdout: &str) -> Option<shipmaster_core::LockCheck> {
    stdout.lines().find_map(|line| {
        let rest = line.strip_prefix("shipcraft: ")?;
        if rest == "no open lock; commit allowed." {
            return Some(shipmaster_core::LockCheck::NoOpenLock);
        }
        if let Some(lock) = rest
            .strip_prefix("all locked cases pass; lock ")
            .and_then(|r| r.strip_suffix(" closes in this commit."))
        {
            return Some(shipmaster_core::LockCheck::Closes { lock: lock.into() });
        }
        rest.strip_prefix("locked cases still fail; lock ")
            .and_then(|r| r.strip_suffix(" stays open."))
            .map(|lock| shipmaster_core::LockCheck::StaysOpen { lock: lock.into() })
    })
}

/// Item 048: `shipcraft check` (the subcommand) in the project, stdin closed, no session
/// marker; the verdict is its standard output's line, since it exits 0 on every verdict.
/// Item 139: with "stays open", the end of its stderr, masked; every error's text, masked.
impl shipmaster_core::ShipcraftCheck for ShipcraftCli {
    fn check(&self) -> Result<shipmaster_core::LockCheck, ToolError> {
        if !self.project.is_dir() {
            return Err(check_failed(format!(
                "{} is not a directory",
                self.project.display()
            )));
        }
        self.gate(CHECK)?;
        let output = self
            .output(
                Command::new(&self.program)
                    .arg("check")
                    .current_dir(&self.project),
                CHECK,
                true,
            )
            .map_err(|error| match error {
                ToolError::TimedOut { what, detail } => ToolError::TimedOut {
                    what,
                    detail: check_output::masked(&detail),
                },
                other => other,
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => match lock_check(&stdout) {
                Some(shipmaster_core::LockCheck::StaysOpen { lock }) => {
                    Ok(check_output::stays_open(lock, &output.stderr))
                }
                Some(verdict) => Ok(verdict),
                None => Err(check_failed(format!(
                    "exited with 0 without a lock line; stdout: {}",
                    check_output::masked(&stdout).trim()
                ))),
            },
            Some(1) => match refusal(&check_output::masked_lines(&stderr)) {
                Some(refusal) => Err(ToolError::Refused(refusal)),
                None => Err(check_failed(format!(
                    "exited with 1 without a refusal; stderr: {}",
                    check_output::masked(&stderr).trim()
                ))),
            },
            Some(code) => Err(check_failed(format!(
                "exited with {code}; stderr: {}",
                check_output::masked(&stderr).trim_end()
            ))),
            None => Err(check_failed(format!(
                "ended by a signal; stderr: {}",
                check_output::masked(&stderr).trim_end()
            ))),
        }
    }
}

/// Item 049: the lock reader's errors.
fn lock_failed(detail: impl Into<String>) -> ToolError {
    ToolError::Failed {
        what: "shipcraft lock".into(),
        detail: detail.into(),
    }
}

impl shipmaster_core::LockFiles for ShipcraftCli {
    fn lock_files(&self, lock: &str) -> Result<Vec<String>, ToolError> {
        let is_lock = lock
            .strip_prefix(".shipcraft/locks/")
            .and_then(|rest| rest.strip_suffix(".json"))
            .is_some_and(|name| !name.is_empty() && !name.contains('/'));
        if !is_lock {
            return Err(lock_failed(format!("{lock} is not a lock path")));
        }
        let bytes = std::fs::read(self.project.join(lock))
            .map_err(|e| lock_failed(format!("cannot read {lock}: {e}")))?;
        let doc: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| lock_failed(format!("{lock} is not a JSON object")))?;
        let serde_json::Value::Object(doc) = doc else {
            return Err(lock_failed(format!("{lock} is not a JSON object")));
        };
        let format = doc.get("format").unwrap_or(&serde_json::Value::Null);
        if !matches!(format.as_u64(), Some(5 | 6)) {
            return Err(lock_failed(format!(
                "{lock} has format {format}; shipmaster reads formats 5 and 6"
            )));
        }
        let Some(serde_json::Value::Object(files)) = doc.get("files") else {
            return Err(lock_failed(format!("{lock} has no files object")));
        };
        let mut paths: Vec<String> = files.keys().cloned().collect();
        paths.sort();
        Ok(paths)
    }
}

impl ShipcraftCli {
    /// Item 049: whether `.shipcraft.toml` sets `[roles] green_start = "beside-red"`
    /// (Shipcraft 2.98.0): `Ok(true)` for that string; `Ok(false)` with no file, no
    /// `[roles]`, no `green_start`, or `"after-red"`; `Failed` (`what` `.shipcraft.toml`)
    /// for any other value or type. Never runs the program.
    pub fn draft_allowed(&self) -> Result<bool, ToolError> {
        let text = match std::fs::read_to_string(self.project.join(CONFIG)) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(config_failed(format!("cannot read {CONFIG}: {e}"))),
        };
        let doc: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| config_failed(e.to_string().trim_end().to_owned()))?;
        let Some(roles) = doc.get("roles") else {
            return Ok(false);
        };
        let toml::Value::Table(roles) = roles else {
            return Err(config_failed("[roles] must be a table"));
        };
        match roles.get("green_start") {
            None => Ok(false),
            Some(toml::Value::String(value)) if value == "beside-red" => Ok(true),
            Some(toml::Value::String(value)) if value == "after-red" => Ok(false),
            Some(_) => Err(config_failed(
                "[roles] green_start is not \"after-red\" or \"beside-red\"",
            )),
        }
    }
}

impl ShipcraftCli {
    /// Item 118: `git <args>` in the project, stdin `/dev/null`, every `GIT_*` variable
    /// dropped, with the short deadline and the stop flag.
    fn git(&self, args: &[&str]) -> Result<Output, ToolError> {
        self.gate(FIX_CONFIG)?;
        let mut command = Command::new("git");
        command.args(args).current_dir(&self.project);
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        let limits = Limits {
            deadline: self.short,
            cancel: self.stop.as_ref().map(Cancel::flag),
        };
        match runner::run(&mut command, None, limits) {
            Ok(Ended::Exited(output)) => Ok(output),
            Ok(Ended::DeadlinePassed { stdout, stderr }) => Err(ToolError::TimedOut {
                what: FIX_CONFIG.into(),
                detail: deadline_detail(limits.deadline, &stdout, &stderr),
            }),
            Ok(Ended::Cancelled) => Err(self.cancelled(FIX_CONFIG)),
            Err(e) => Err(fix_config_failed(format!("cannot run git: {e}"))),
        }
    }

    /// Item 118: `.shipcraft.toml` at `origin/<base>`; `None` when that ref or the file there
    /// is missing.
    fn base_config(&self, base: &str) -> Result<Option<String>, ToolError> {
        let reference = format!("refs/remotes/origin/{base}");
        let output = self.git(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{reference}^{{commit}}"),
        ])?;
        match output.status.code() {
            Some(0) => {}
            Some(1) => return Ok(None),
            _ => {
                return Err(fix_config_failed(format!(
                    "git rev-parse {reference} failed"
                )));
            }
        }
        let commit = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let object = format!("{commit}:{CONFIG}");
        if !self.git(&["cat-file", "-e", &object])?.status.success() {
            return Ok(None);
        }
        let output = self.git(&["cat-file", "blob", &object])?;
        if !output.status.success() {
            return Err(fix_config_failed(format!(
                "git cat-file blob {object} failed"
            )));
        }
        String::from_utf8(output.stdout)
            .map(Some)
            .map_err(|_| fix_config_failed(format!("{object} is not UTF-8")))
    }
}

/// Item 118, choice 4: recheck mode only for `ci = "github"` with named suite checks.
fn ci_mode(text: &str) -> Result<shipmaster_core::CiMode, ToolError> {
    use shipmaster_core::CiMode;
    let doc: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| fix_config_failed(e.to_string().trim_end().to_owned()))?;
    let execution = match doc.get("execution") {
        None => return Ok(CiMode::Status),
        Some(toml::Value::Table(execution)) => execution,
        Some(_) => return Err(fix_config_failed("[execution] is not a table")),
    };
    let names = match execution.get("suite_checks") {
        None => vec![],
        Some(toml::Value::Array(names)) => names
            .iter()
            .map(|name| {
                name.as_str().map(str::to_owned).ok_or_else(|| {
                    fix_config_failed("[execution] suite_checks holds a value that is not a string")
                })
            })
            .collect::<Result<Vec<String>, ToolError>>()?,
        Some(_) => {
            return Err(fix_config_failed(
                "[execution] suite_checks is not an array of strings",
            ));
        }
    };
    let github = execution.get("ci").and_then(toml::Value::as_str) == Some("github");
    if github && !names.is_empty() {
        Ok(CiMode::Recheck(names))
    } else {
        Ok(CiMode::Status)
    }
}

impl shipmaster_core::CiConfig for ShipcraftCli {
    fn ci_mode(&self, base: &str) -> Result<shipmaster_core::CiMode, ToolError> {
        if let Some(text) = self.base_config(base)? {
            return ci_mode(&text);
        }
        let path = self.project.join(CONFIG);
        match std::fs::read_to_string(&path) {
            Ok(text) => ci_mode(&text),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(shipmaster_core::CiMode::Status),
            Err(e) => Err(fix_config_failed(format!(
                "cannot read {}: {e}",
                path.display()
            ))),
        }
    }
}
