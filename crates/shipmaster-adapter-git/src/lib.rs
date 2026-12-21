//! Adapter: version control through the `git` program, behind the core's `VcsRead`,
//! `VcsWrite`, `VcsHistory` and `VcsDirs` ports (ADR-004). Every git child runs in the
//! project with standard input `/dev/null`, every inherited `GIT_*` variable removed, and
//! `GIT_CEILING_DIRECTORIES` set to the canonical parent of the canonical project, so git
//! never finds a repository above the project.
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

use shipmaster_core::{Refusal, Sha, ToolError, VcsHistory, VcsRead, VcsWrite};
use shipmaster_platform::Cancel;
use shipmaster_platform::runner::{
    self, Ended, LONG_DEADLINE, Limits, SHORT_DEADLINE, deadline_detail,
};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Runs `git` in the project, with every `GIT_*` variable removed from its environment
/// and `GIT_CEILING_DIRECTORIES` set to the canonical parent of the project.
pub struct GitCli {
    project: PathBuf,
    program: PathBuf,
    /// `None`: orq's own environment, read when a child starts.
    environment: Option<Vec<(OsString, OsString)>>,
    /// Item 055: once set, no git starts (item 081: a cancel, `with_stop`'s or
    /// `with_cancel`'s).
    stop: Option<Cancel>,
    /// Item 096: `with_cancel`'s cancelled call returns `Cancelled`; `with_stop`'s parks.
    returns: bool,
    /// Item 078: the deadline of every git but the long class.
    short: Duration,
    /// Item 078: the deadline of `git commit`, `git switch` and `git worktree add`.
    long: Duration,
}
impl GitCli {
    /// Item 078: `git commit`, `git switch` and `git worktree add` get `long` and no cancel;
    /// every other git `short` and the stop flag as its cancel (choice 7).
    pub fn with_deadlines(mut self, short: Duration, long: Duration) -> GitCli {
        self.short = short;
        self.long = long;
        self
    }

    /// Item 055: once `stop` is set, every call that would start git parks the calling thread
    /// for good instead, and no git starts; the process then ends. The flag is read at each
    /// call. Values this one makes for another folder keep the flag. Only for a process that
    /// ends after a cancel (orq run); a caller that lives on passes `with_cancel`.
    pub fn with_stop(mut self, stop: &'static AtomicBool) -> GitCli {
        self.stop = Some(Cancel::watching(stop));
        self.returns = false;
        self
    }

    /// Item 081: `with_stop` over a cancel of the caller's; item 096: a cancelled call
    /// returns `Cancelled` instead of parking.
    pub fn with_cancel(mut self, cancel: Cancel) -> GitCli {
        self.stop = Some(cancel);
        self.returns = true;
        self
    }

    /// Item 055: once the stop flag is set, no git starts.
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

    /// `git` from PATH, with orq's environment as the base; a missing one is `Missing { program: "git" }`.
    pub fn new(project: &Path) -> GitCli {
        Self::with_program(project, Path::new("git"))
    }
    /// Runs that program; a missing one is `Missing { program: <that path> }`.
    pub fn with_program(project: &Path, program: &Path) -> GitCli {
        Self {
            project: project.to_owned(),
            program: program.to_owned(),
            environment: None,
            stop: None,
            returns: false,
            short: SHORT_DEADLINE,
            long: LONG_DEADLINE,
        }
    }
    /// The children's base environment is exactly these variables, minus every `GIT_*` one,
    /// plus the adapter's own `GIT_CEILING_DIRECTORIES`.
    pub fn with_environment(mut self, vars: &[(&str, &str)]) -> GitCli {
        self.environment = Some(
            vars.iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
                .collect(),
        );
        self
    }

    /// Runs git with `args`; `what` names the command in errors ("git <subcommand>").
    /// Returns the output whatever the exit code; only a child that did not start is `Err`.
    fn run(&self, what: &str, args: &[&str]) -> Result<Output, ToolError> {
        self.run_with(what, args, &[])
    }

    /// `run`, with `extra` added to the child's environment after the `GIT_*` strip.
    fn run_with(
        &self,
        what: &str,
        args: &[&str],
        extra: &[(&str, &str)],
    ) -> Result<Output, ToolError> {
        self.run_full(what, args, extra, None)
    }

    /// `run_with`, with `input` (when given) written to the child's standard input.
    fn run_full(
        &self,
        what: &str,
        args: &[&str],
        extra: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> Result<Output, ToolError> {
        let failed = |detail: String| ToolError::Failed {
            what: what.into(),
            detail,
        };
        // Never run git without its ceiling: the project must resolve first.
        let project = self.project.canonicalize().map_err(|e| {
            failed(format!(
                "cannot resolve the project {}: {e}",
                self.project.display()
            ))
        })?;
        let ceiling = project.parent().ok_or_else(|| {
            failed(format!(
                "the project {} has no parent folder to stop git at",
                project.display()
            ))
        })?;
        let base: Vec<(OsString, OsString)> = match &self.environment {
            Some(vars) => vars.clone(),
            None => std::env::vars_os().collect(),
        };
        self.gate(what)?;
        let mut command = Command::new(&self.program);
        command.args(args).current_dir(&project).env_clear();
        for (name, value) in base {
            if !name.as_encoded_bytes().starts_with(b"GIT_") {
                command.env(name, value);
            }
        }
        command.env("GIT_CEILING_DIRECTORIES", ceiling);
        for (name, value) in extra {
            command.env(name, value);
        }
        // Item 078: a command that may run hooks gets the long deadline and no cancel.
        let limits = if matches!(what, "git commit" | "git switch" | "git worktree add") {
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
        match runner::run(&mut command, input, limits) {
            Ok(Ended::Exited(output)) => Ok(output),
            Ok(Ended::DeadlinePassed { stdout, stderr }) => Err(ToolError::TimedOut {
                what: what.into(),
                detail: deadline_detail(limits.deadline, &stdout, &stderr),
            }),
            Ok(Ended::Cancelled) => Err(self.cancelled(what)),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(ToolError::Missing {
                program: self.program.to_string_lossy().into_owned(),
            }),
            Err(e) => Err(failed(format!(
                "cannot run {}: {e}",
                self.program.display()
            ))),
        }
    }

    /// The same git, run in `path`.
    fn at(&self, path: &Path) -> GitCli {
        GitCli {
            project: path.to_owned(),
            program: self.program.clone(),
            environment: self.environment.clone(),
            stop: self.stop.clone(),
            returns: self.returns,
            short: self.short,
            long: self.long,
        }
    }

    /// Runs git and returns its stdout on exit 0; any other end is `Failed`.
    fn stdout(&self, what: &str, args: &[&str]) -> Result<Vec<u8>, ToolError> {
        let output = self.run(what, args)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            })
        }
    }
}

/// Item 067: each `sharedindex.*` file of the git dir `dir` with its access and
/// modification times, for `restore_times`. A file that cannot be read is left out.
fn shared_index_times(dir: &Path) -> Vec<(PathBuf, std::fs::FileTimes, std::time::SystemTime)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("sharedindex.")
            {
                return None;
            }
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path).ok()?;
            if !metadata.is_file() {
                return None;
            }
            let modified = metadata.modified().ok()?;
            let times = std::fs::FileTimes::new()
                .set_accessed(metadata.accessed().ok()?)
                .set_modified(modified);
            Some((path, times, modified))
        })
        .collect()
}

/// Item 067: puts back the times of each shared index whose modification time git
/// changed during the status read; its bytes git never changes there.
fn restore_times(shared: &[(PathBuf, std::fs::FileTimes, std::time::SystemTime)]) {
    for (path, times, modified) in shared {
        let Ok(metadata) = std::fs::symlink_metadata(path) else {
            continue;
        };
        if !metadata.is_file() || metadata.modified().ok().as_ref() == Some(modified) {
            continue;
        }
        if let Ok(file) = std::fs::File::open(path) {
            let _ = file.set_times(*times);
        }
    }
}

/// How a failed child ended: its exit code and the last line of stderr that is not blank
/// (stdout's when stderr has none).
fn ended(output: &Output) -> String {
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

/// The NUL-terminated records of `-z` output, each as UTF-8.
fn records(what: &str, stdout: &[u8]) -> Result<Vec<String>, ToolError> {
    stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .map(|record| {
            String::from_utf8(record.to_vec()).map_err(|_| ToolError::Failed {
                what: what.into(),
                detail: format!("a path is not UTF-8: {}", String::from_utf8_lossy(record)),
            })
        })
        .collect()
}

fn sorted(mut paths: Vec<String>) -> Vec<String> {
    paths.sort();
    paths.dedup();
    paths
}

/// The text of the first tool refusal on stderr: from a `<by> refused: ` line to the end.
fn refusal(stderr: &str) -> Option<Refusal> {
    let mut start = 0;
    for line in stderr.split_inclusive('\n') {
        if line.contains(" refused: ")
            && let Some(refusal) = Refusal::verbatim(&stderr[start..])
        {
            return Some(refusal);
        }
        start += line.len();
    }
    None
}

impl GitCli {
    /// `git show-ref --verify --quiet <reference>`: exit 0 `true`, exit 1 `false`.
    fn show_ref(&self, reference: &str) -> Result<bool, ToolError> {
        const WHAT: &str = "git show-ref";
        let output = self.run(WHAT, &["show-ref", "--verify", "--quiet", reference])?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(ToolError::Failed {
                what: WHAT.into(),
                detail: ended(&output),
            }),
        }
    }
}

impl VcsRead for GitCli {
    /// Item 141: the path `git worktree list` gives for the checkout of `branch`.
    fn checkout_of(&self, branch: &str) -> Result<Option<PathBuf>, ToolError> {
        let entries = shipmaster_core::Worktrees::list(self)?;
        Ok(entries
            .into_iter()
            .find(|entry| entry.branch() == Some(branch))
            .map(|entry| entry.path().to_path_buf()))
    }

    fn root(&self) -> Result<PathBuf, ToolError> {
        const WHAT: &str = "git rev-parse";
        let output = self.run(WHAT, &["rev-parse", "--show-toplevel"])?;
        let failed = |detail: String| ToolError::Failed {
            what: WHAT.into(),
            detail,
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(failed(format!(
                "{} is not the top folder of a git checkout: {}",
                self.project.display(),
                one_line(&stderr, &ended(&output))
            )));
        }
        let shown = String::from_utf8_lossy(&output.stdout);
        let shown = shown.trim_end_matches(['\n', '\r']);
        let top = Path::new(shown)
            .canonicalize()
            .map_err(|e| failed(format!("cannot resolve the top folder {shown}: {e}")))?;
        let project = self.project.canonicalize().map_err(|e| {
            failed(format!(
                "cannot resolve the project {}: {e}",
                self.project.display()
            ))
        })?;
        if top == project {
            Ok(top)
        } else {
            Err(failed(format!(
                "{} is not the top folder of its git checkout, {}",
                self.project.display(),
                top.display()
            )))
        }
    }

    fn current_branch(&self) -> Result<String, ToolError> {
        const WHAT: &str = "git symbolic-ref";
        // The full reference, never the short form: git shortens a branch that shares a
        // tag's name to `heads/<name>`.
        let stdout = self.stdout(WHAT, &["symbolic-ref", "--quiet", "HEAD"])?;
        let reference = String::from_utf8(stdout).map_err(|_| ToolError::Failed {
            what: WHAT.into(),
            detail: "the branch reference is not UTF-8".into(),
        })?;
        let reference = reference.trim_end_matches(['\n', '\r']);
        if reference.is_empty() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: "git printed no branch reference".into(),
            });
        }
        match reference.strip_prefix("refs/heads/") {
            Some(name) if !name.is_empty() => Ok(name.to_owned()),
            _ => Err(ToolError::Failed {
                what: WHAT.into(),
                detail: format!("HEAD is not on a branch: {reference}"),
            }),
        }
    }

    fn branch_exists(&self, name: &str) -> Result<bool, ToolError> {
        self.show_ref(&format!("refs/heads/{name}"))
    }

    /// Item 040: `git show-ref --verify --quiet refs/tags/<name>`.
    fn tag_exists(&self, name: &str) -> Result<bool, ToolError> {
        self.show_ref(&format!("refs/tags/{name}"))
    }

    fn changed_paths(&self) -> Result<Vec<String>, ToolError> {
        const WHAT: &str = "git status";
        // Item 067: a read never writes the index, so git takes no optional lock here.
        // A split index's shared file is freshened by any read of it (git's
        // `freshen_shared_index`), so its times are put back once git exits.
        let shared = self
            .rev_parse_dir("--git-dir")
            .map(|dir| shared_index_times(&dir))
            .unwrap_or_default();
        let output = self.run_with(
            WHAT,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--no-renames",
            ],
            &[("GIT_OPTIONAL_LOCKS", "0")],
        );
        restore_times(&shared);
        let output = output?;
        if !output.status.success() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: ended(&output),
            });
        }
        let stdout = output.stdout;
        let paths = records(WHAT, &stdout)?
            .into_iter()
            .map(|record| match record.get(3..) {
                Some(path) if record.as_bytes().get(2) == Some(&b' ') && !path.is_empty() => {
                    Ok(path.to_owned())
                }
                _ => Err(ToolError::Failed {
                    what: WHAT.into(),
                    detail: format!("unexpected record: {record:?}"),
                }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(sorted(paths))
    }

    fn changed_since(&self, base: &str) -> Result<Vec<String>, ToolError> {
        const WHAT: &str = "git diff";
        // A bare name resolves to a tag before a branch; the base is always the branch.
        let range = format!("refs/heads/{base}...HEAD");
        let stdout = self.stdout(
            WHAT,
            &["diff", "--name-only", "-z", "--no-renames", &range, "--"],
        )?;
        Ok(sorted(records(WHAT, &stdout)?))
    }

    fn is_committed(&self, path: &str) -> Result<bool, ToolError> {
        if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == "..") {
            return Ok(false);
        }
        const WHAT: &str = "git ls-tree";
        let stdout = self.stdout(
            WHAT,
            &[
                "--literal-pathspecs",
                "ls-tree",
                "-z",
                "--full-tree",
                "HEAD",
                "--",
                path,
            ],
        )?;
        let entries = records(WHAT, &stdout)?;
        // Each entry is "<mode> SP <type> SP <object> TAB <path>".
        Ok(match &entries[..] {
            [entry] => entry
                .split_once('\t')
                .is_some_and(|(meta, name)| name == path && meta.split(' ').nth(1) == Some("blob")),
            _ => false,
        })
    }
}

impl VcsWrite for GitCli {
    fn create_branch(&self, name: &str) -> Result<(), ToolError> {
        self.stdout("git switch", &["switch", "-c", name])
            .map(|_| ())
    }

    fn stage_all(&self) -> Result<(), ToolError> {
        self.stdout("git add", &["add", "--all"]).map(|_| ())
    }

    fn commit(&self, message: &str) -> Result<(), ToolError> {
        const WHAT: &str = "git commit";
        let output = self.run(WHAT, &["commit", "-m", message])?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        match refusal(&stderr) {
            Some(refusal) => Err(ToolError::Refused(refusal)),
            None => Err(ToolError::Failed {
                what: WHAT.into(),
                detail: ended(&output),
            }),
        }
    }
}

/// `text`'s lines, trimmed and joined by spaces; `fallback` when it has none.
fn one_line(text: &str, fallback: &str) -> String {
    let joined = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.is_empty() {
        fallback.to_owned()
    } else {
        joined
    }
}

impl VcsHistory for GitCli {
    fn head(&self) -> Result<String, ToolError> {
        const WHAT: &str = "git rev-parse";
        let stdout = self.stdout(WHAT, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let id = String::from_utf8(stdout).map_err(|_| ToolError::Failed {
            what: WHAT.into(),
            detail: "the commit id is not UTF-8".into(),
        })?;
        let id = id.trim_end_matches(['\n', '\r']);
        if id.is_empty() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: "git printed no commit id".into(),
            });
        }
        Ok(id.to_owned())
    }

    fn contains(&self, commit: &str) -> Result<bool, ToolError> {
        // Only a full commit id reaches git, so no argument can start with `-`.
        if Sha::parse(commit).is_none() {
            return Ok(false);
        }
        const WHAT: &str = "git merge-base";
        let output = self.run(WHAT, &["merge-base", "--is-ancestor", commit, "HEAD"])?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(ToolError::Failed {
                what: WHAT.into(),
                detail: ended(&output),
            }),
        }
    }

    fn changed_by_head(&self) -> Result<Vec<String>, ToolError> {
        const WHAT: &str = "git diff-tree";
        let stdout = self.stdout(
            WHAT,
            &[
                "diff-tree",
                "--root",
                "--no-commit-id",
                "--name-only",
                "-r",
                "-z",
                "--no-renames",
                "HEAD",
            ],
        )?;
        records(WHAT, &stdout)
    }
}

impl GitCli {
    /// `git rev-parse --path-format=absolute <flag>`: the printed path, without its newline.
    /// A non-zero exit is `root()`'s refusal text (item 012's `VcsDirs`).
    fn rev_parse_dir(&self, flag: &str) -> Result<PathBuf, ToolError> {
        const WHAT: &str = "git rev-parse";
        let output = self.run(WHAT, &["rev-parse", "--path-format=absolute", flag])?;
        let failed = |detail: String| ToolError::Failed {
            what: WHAT.into(),
            detail,
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(failed(format!(
                "{} is not the top folder of a git checkout: {}",
                self.project.display(),
                one_line(&stderr, &ended(&output))
            )));
        }
        let shown = String::from_utf8(output.stdout)
            .map_err(|_| failed(format!("the path git printed for {flag} is not UTF-8")))?;
        let shown = shown.trim_end_matches(['\n', '\r']);
        if shown.is_empty() {
            return Err(failed(format!("git printed no path for {flag}")));
        }
        Ok(PathBuf::from(shown))
    }
}

impl shipmaster_core::VcsDirs for GitCli {
    fn git_dir(&self) -> Result<PathBuf, ToolError> {
        self.rev_parse_dir("--git-dir")
    }
    fn common_dir(&self) -> Result<PathBuf, ToolError> {
        self.rev_parse_dir("--git-common-dir")
    }
}

impl shipmaster_core::VcsRange for GitCli {
    fn changed_from(&self, from: &shipmaster_core::Sha) -> Result<Vec<String>, ToolError> {
        const WHAT: &str = "git diff";
        let stdout = self.stdout(
            WHAT,
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                from.as_str(),
                "HEAD",
                "--",
            ],
        )?;
        Ok(sorted(records(WHAT, &stdout)?))
    }
}

/// One `git worktree list --porcelain -z` record, its lines without their NULs.
fn worktree_entry(lines: &[&str]) -> Result<shipmaster_core::WorktreeEntry, ToolError> {
    const WHAT: &str = "git worktree list";
    let failed = |detail: String| ToolError::Failed {
        what: WHAT.into(),
        detail,
    };
    let path = lines
        .iter()
        .find_map(|line| line.strip_prefix("worktree "))
        .ok_or_else(|| failed(format!("a record has no worktree line: {lines:?}")))?;
    let mut entry = shipmaster_core::WorktreeEntry::new(Path::new(path));
    for line in lines {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        entry = match key {
            "HEAD" => match Sha::parse(value) {
                Some(head) => entry.with_head(head),
                None => entry,
            },
            "branch" => match value.strip_prefix("refs/heads/") {
                Some(name) => entry.with_branch(name),
                None => entry,
            },
            "prunable" => entry.with_prunable(),
            "locked" => entry.with_locked(value),
            _ => entry,
        };
    }
    Ok(entry)
}

impl shipmaster_core::Worktrees for GitCli {
    fn list(&self) -> Result<Vec<shipmaster_core::WorktreeEntry>, ToolError> {
        const WHAT: &str = "git worktree list";
        let stdout = self.stdout(WHAT, &["worktree", "list", "--porcelain", "-z"])?;
        let text = String::from_utf8(stdout).map_err(|e| ToolError::Failed {
            what: WHAT.into(),
            detail: format!(
                "a path is not UTF-8: {}",
                String::from_utf8_lossy(e.as_bytes())
            ),
        })?;
        // Each line ends with NUL, and an empty line (a lone NUL) ends each record.
        let mut entries = Vec::new();
        let mut record: Vec<&str> = Vec::new();
        for line in text.split('\0') {
            if line.is_empty() {
                if !record.is_empty() {
                    entries.push(worktree_entry(&record)?);
                    record.clear();
                }
            } else {
                record.push(line);
            }
        }
        if !record.is_empty() {
            entries.push(worktree_entry(&record)?);
        }
        Ok(entries)
    }

    fn add(&self, path: &Path, branch: &str, from: Option<&str>) -> Result<(), ToolError> {
        const WHAT: &str = "git worktree add";
        // git makes the branch before it checks the path (item 017 fact 5).
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: format!("{} already exists", path.display()),
            });
        }
        let shown = path.to_str().ok_or_else(|| ToolError::Failed {
            what: WHAT.into(),
            detail: format!("the path is not UTF-8: {}", path.display()),
        })?;
        let output = match from {
            Some(from) => {
                let start = format!("refs/heads/{from}");
                self.stdout(
                    WHAT,
                    &["worktree", "add", "-b", branch, "--", shown, &start],
                )
            }
            None => self.stdout(WHAT, &["worktree", "add", "--", shown, branch]),
        };
        output.map(|_| ())
    }

    fn remove(&self, path: &Path) -> Result<(), ToolError> {
        const WHAT: &str = "git worktree remove";
        let shown = path.to_str().ok_or_else(|| ToolError::Failed {
            what: WHAT.into(),
            detail: format!("the path is not UTF-8: {}", path.display()),
        })?;
        self.stdout(WHAT, &["worktree", "remove", "--", shown])?;
        // Only an empty parent goes: `remove_dir` never removes a folder that holds anything.
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        Ok(())
    }

    fn worktree_git_dir(&self, path: &Path) -> Result<PathBuf, ToolError> {
        let worktree = GitCli {
            project: path.to_owned(),
            program: self.program.clone(),
            environment: self.environment.clone(),
            stop: self.stop.clone(),
            returns: self.returns,
            short: self.short,
            long: self.long,
        };
        worktree.rev_parse_dir("--git-dir")
    }

    fn delete_branch(&self, branch: &str, at: &Sha) -> Result<(), ToolError> {
        let reference = format!("refs/heads/{branch}");
        self.stdout(
            "git update-ref",
            &["update-ref", "-d", &reference, at.as_str()],
        )
        .map(|_| ())
    }

    fn holds(&self, branch: &str, path: &str) -> Result<bool, ToolError> {
        if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == "..") {
            return Ok(false);
        }
        const WHAT: &str = "git ls-tree";
        let reference = format!("refs/heads/{branch}");
        let stdout = self.stdout(
            WHAT,
            &[
                "--literal-pathspecs",
                "ls-tree",
                "-z",
                "--full-tree",
                &reference,
                "--",
                path,
            ],
        )?;
        let entries = records(WHAT, &stdout)?;
        // Each entry is "<mode> SP <type> SP <object> TAB <path>".
        Ok(match &entries[..] {
            [entry] => entry
                .split_once('\t')
                .is_some_and(|(meta, name)| name == path && meta.split(' ').nth(1) == Some("blob")),
            _ => false,
        })
    }

    /// Item 151: the folder is there.
    fn present(&self, path: &Path) -> bool {
        path.is_dir()
    }

    /// Item 060: the parent canonicalized, joined with the last part, which is never followed;
    /// `path` unchanged when either is missing or the parent cannot be canonicalized.
    fn resolve(&self, path: &Path) -> PathBuf {
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(last)) => match std::fs::canonicalize(parent) {
                Ok(folder) => folder.join(last),
                Err(_) => path.to_path_buf(),
            },
            _ => path.to_path_buf(),
        }
    }
}

/// Item 028: the local branches under `refs/heads/item/`, read with one `git for-each-ref`.
impl shipmaster_core::ItemBranches for GitCli {
    fn item_branches(&self) -> Result<Vec<String>, ToolError> {
        let out = self.stdout(
            "git for-each-ref",
            &["for-each-ref", "--format=%(refname)", "refs/heads/item/"],
        )?;
        Ok(out
            .split(|byte| *byte == b'\n')
            .map(String::from_utf8_lossy)
            .filter(|line| line.starts_with("refs/heads/item/"))
            .map(|line| line["refs/heads/".len()..].to_string())
            .collect())
    }
}

/// Item 035: a file at the tip of a local branch, read with one `git cat-file blob`.
/// It writes nothing.
impl shipmaster_core::BranchFiles for GitCli {
    fn file_at(&self, branch: &str, path: &str) -> Result<String, ToolError> {
        const WHAT: &str = "git cat-file";
        let failed = |detail: String| ToolError::Failed {
            what: WHAT.into(),
            detail,
        };
        // A `./` path is read from git's working folder, not the top folder: refuse it
        // before git runs, with `..`, an absolute path and the empty path.
        if path.is_empty()
            || path.starts_with('/')
            || path.split('/').any(|part| part == "." || part == "..")
        {
            return Err(failed(format!(
                "path \"{}\" is not inside the project",
                path.escape_debug()
            )));
        }
        let object = format!("refs/heads/{branch}:{path}");
        let stdout = self.stdout(WHAT, &["cat-file", "blob", &object])?;
        String::from_utf8(stdout).map_err(|_| failed(format!("{object} is not UTF-8")))
    }
}

impl GitCli {
    /// `git remote get-url origin`: `Ok(false)` on exit 2 (no `origin`), `Ok(true)` on exit 0.
    fn has_origin(&self) -> Result<bool, ToolError> {
        let what = "git remote";
        let output = self.run(what, &["remote", "get-url", "origin"])?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(2) => Ok(false),
            _ => Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            }),
        }
    }

    /// `git symbolic-ref --quiet refs/remotes/origin/<base>`: `Ok(())` on exit 1 (not a
    /// symbolic ref); exit 0 is `Failed` naming its target, any other end is `Failed`.
    fn remote_base_not_symbolic(&self, base: &str) -> Result<(), ToolError> {
        let what = "git symbolic-ref";
        let name = format!("refs/remotes/origin/{base}");
        let output = self.run(what, &["symbolic-ref", "--quiet", &name])?;
        match output.status.code() {
            Some(1) => Ok(()),
            Some(0) => Err(ToolError::Failed {
                what: what.into(),
                detail: format!(
                    "{name} is a symbolic ref to {}",
                    String::from_utf8_lossy(&output.stdout).trim()
                ),
            }),
            _ => Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            }),
        }
    }

    /// `git for-each-ref --format=%(refname) %(symref) refs/heads`: `Failed` naming the first
    /// local branch that is a symbolic ref and its target; `Ok(())` when none is.
    fn no_symbolic_local_branch(&self) -> Result<(), ToolError> {
        let what = "git for-each-ref";
        let output = self.run(
            what,
            &[
                "for-each-ref",
                "--format=%(refname) %(symref)",
                "refs/heads",
            ],
        )?;
        if !output.status.success() {
            return Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            });
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let symbolic = text.lines().find_map(|line| {
            let (refname, symref) = line.split_once(' ')?;
            (!symref.is_empty()).then(|| (refname.to_owned(), symref.to_owned()))
        });
        match symbolic {
            Some((refname, symref)) => Err(ToolError::Failed {
                what: what.into(),
                detail: format!("{refname} is a symbolic ref to {symref}"),
            }),
            None => Ok(()),
        }
    }

    /// Refuses a filesystem symlink on the ref paths the base fetch writes through (item 061):
    /// `refs/remotes`, `refs/remotes/origin` and each part of `refs/remotes/origin/<base>`, then
    /// `refs/heads` and each part of `refs/heads/<base>`, in the common git dir, wherever it
    /// points. A missing part, or a part below a regular file, ends that list.
    fn no_symlinked_base_refs(&self, base: &str) -> Result<(), ToolError> {
        const WHAT: &str = "git refs";
        let failed = |detail: String| ToolError::Failed {
            what: WHAT.into(),
            detail,
        };
        let common = self.rev_parse_dir("--git-common-dir")?;
        let usable = common.is_absolute()
            && std::fs::metadata(common.join("refs")).is_ok_and(|meta| meta.is_dir());
        if !usable {
            return Err(failed(format!(
                "cannot use the common git dir git printed: {}",
                common.display()
            )));
        }
        // Each list: its first folder under `refs`, then each part below it, as relative names.
        let walk = |start: &[&str]| -> Vec<String> {
            let mut name = String::from("refs");
            start
                .iter()
                .copied()
                .chain(base.split('/'))
                .map(|part| {
                    name = format!("{name}/{part}");
                    name.clone()
                })
                .collect()
        };
        for names in [walk(&["remotes", "origin"]), walk(&["heads"])] {
            for name in names {
                match std::fs::symlink_metadata(common.join(&name)) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        return Err(failed(format!("{name} is a symlink")));
                    }
                    Ok(_) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                        ) =>
                    {
                        break;
                    }
                    Err(error) => return Err(failed(format!("cannot read {name}: {error}"))),
                }
            }
        }
        Ok(())
    }

    /// `git rev-parse --verify --quiet <name>^{commit}`: `Ok(false)` on exit 1.
    fn ref_exists(&self, name: &str) -> Result<bool, ToolError> {
        let what = "git rev-parse";
        let spec = format!("{name}^{{commit}}");
        let output = self.run(what, &["rev-parse", "--verify", "--quiet", &spec])?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            }),
        }
    }
}

/// A failed fetch's detail: the exit and the first stderr line that starts with `fatal: `,
/// or `ended`'s text when there is none.
fn fetch_ended(output: &Output) -> String {
    let fatal = String::from_utf8_lossy(&output.stderr)
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("fatal: "))
        .map(str::to_owned);
    match fatal {
        Some(line) => match output.status.code() {
            Some(code) => format!("exit {code}: {line}"),
            None => format!("ended by a signal: {line}"),
        },
        None => ended(output),
    }
}

impl shipmaster_core::BaseRead for GitCli {
    fn base_state(&self, base: &str) -> Result<shipmaster_core::BaseState, ToolError> {
        use shipmaster_core::BaseState;
        if !self.has_origin()? {
            return Ok(BaseState::NoOrigin);
        }
        self.remote_base_not_symbolic(base)?;
        self.no_symbolic_local_branch()?;
        self.no_symlinked_base_refs(base)?;
        let remote = format!("refs/remotes/origin/{base}");
        let local = format!("refs/heads/{base}");
        if !self.ref_exists(&remote)? {
            return Ok(BaseState::NotFetched);
        }
        if !self.ref_exists(&local)? {
            return Err(ToolError::Failed {
                what: "git rev-parse".into(),
                detail: format!("no local branch {base}"),
            });
        }
        let what = "git rev-list";
        let range = format!("{local}..{remote}");
        let output = self.run(what, &["rev-list", "--count", &range, "--"])?;
        if !output.status.success() {
            return Err(ToolError::Failed {
                what: what.into(),
                detail: ended(&output),
            });
        }
        let count = std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(|text| text.strip_suffix('\n'))
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok());
        match count {
            Some(0) => Ok(BaseState::Current),
            Some(n) => Ok(BaseState::Behind(n)),
            None => Err(ToolError::Failed {
                what: what.into(),
                detail: format!(
                    "cannot read the count: {}",
                    String::from_utf8_lossy(&output.stdout).trim()
                ),
            }),
        }
    }
}
impl shipmaster_core::RemoteBase for GitCli {
    fn fetch_base(&self, base: &str) -> Result<shipmaster_core::BaseState, ToolError> {
        if !self.has_origin()? {
            return Ok(shipmaster_core::BaseState::NoOrigin);
        }
        self.remote_base_not_symbolic(base)?;
        self.no_symbolic_local_branch()?;
        self.no_symlinked_base_refs(base)?;
        let what = "git fetch";
        let refspec = format!("+refs/heads/{base}:refs/remotes/origin/{base}");
        let output = self.run_with(
            what,
            &[
                "fetch",
                "--refmap=",
                "--no-tags",
                "--no-prune",
                "--no-write-fetch-head",
                "--no-recurse-submodules",
                "--no-auto-maintenance",
                "--quiet",
                "origin",
                &refspec,
            ],
            &[
                ("GIT_TERMINAL_PROMPT", "0"),
                ("GIT_CONFIG_COUNT", "1"),
                ("GIT_CONFIG_KEY_0", "credential.interactive"),
                ("GIT_CONFIG_VALUE_0", "false"),
            ],
        )?;
        if !output.status.success() {
            return Err(ToolError::Failed {
                what: what.into(),
                detail: fetch_ended(&output),
            });
        }
        shipmaster_core::BaseRead::base_state(self, base)
    }
}

/// Item 037: git's stash for the wrong-test repair, through this adapter's own `run`.
impl shipmaster_core::VcsStash for GitCli {
    fn stash_entries(&self) -> Result<Vec<(shipmaster_core::Sha, String)>, ToolError> {
        let what = "git stash list";
        let stdout = self.stdout(what, &["stash", "list", "--format=%H%x09%gs"])?;
        let text = String::from_utf8_lossy(&stdout);
        text.lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                line.split_once('\t')
                    .and_then(|(id, subject)| {
                        Some((shipmaster_core::Sha::parse(id)?, subject.to_owned()))
                    })
                    .ok_or_else(|| ToolError::Failed {
                        what: what.into(),
                        detail: format!("not an entry: {line}"),
                    })
            })
            .collect()
    }

    fn stash_push(&self, message: &str) -> Result<(), ToolError> {
        self.stash_push_unstaging(message, &[])
    }

    fn stash_push_unstaging(&self, message: &str, paths: &[String]) -> Result<(), ToolError> {
        // Item 037, choice 6: the stash never holds the report. A GREEN may have staged
        // it before orq moved it away; its index entry goes back to HEAD's (none), and
        // the other staged work stays staged. Item 042: in any ASCII case, as core's rule.
        // Item 043: and each given path, literally (the report's other spellings).
        let report = format!(":(top,icase,literal){}", shipmaster_core::WRONG_TEST_FILE);
        let given: Vec<String> = paths
            .iter()
            .map(|path| format!(":(top,literal){path}"))
            .collect();
        let mut args = vec!["reset", "-q", "--", report.as_str()];
        args.extend(given.iter().map(String::as_str));
        self.stdout("git reset", &args)?;
        self.stdout(
            "git stash push",
            &["stash", "push", "--include-untracked", "-m", message],
        )
        .map(|_| ())
    }

    /// Item 146: the report's index entry, in any ASCII case, goes back to HEAD's; no file
    /// changes.
    fn unstage_report(&self) -> Result<(), ToolError> {
        let report = format!(":(top,icase,literal){}", shipmaster_core::WRONG_TEST_FILE);
        self.stdout("git reset", &["reset", "-q", "--", report.as_str()])
            .map(|_| ())
    }

    fn stash_restore(&self, stash: &shipmaster_core::Sha) -> Result<(), ToolError> {
        let id = stash.as_str();
        self.stdout("git stash apply", &["stash", "apply", id])?;
        // The drop of exactly that entry: its index, checked right before the drop.
        let what = "git stash drop";
        let moved = || ToolError::Failed {
            what: what.into(),
            detail: format!("stash {id} moved in git stash list; it is kept"),
        };
        let listed = self.stdout(what, &["stash", "list", "--format=%H"])?;
        let n = String::from_utf8_lossy(&listed)
            .lines()
            .position(|line| shipmaster_core::Sha::parse(line.trim()) == Some(*stash))
            .ok_or_else(moved)?;
        let entry = format!("stash@{{{n}}}");
        let at = self.run(what, &["rev-parse", "--verify", "-q", &entry])?;
        let same = at.status.success()
            && shipmaster_core::Sha::parse(String::from_utf8_lossy(&at.stdout).trim())
                == Some(*stash);
        if !same {
            return Err(moved());
        }
        self.stdout(what, &["stash", "drop", "-q", &entry])
            .map(|_| ())
    }
}

/// `path` as UTF-8, for git's arguments.
fn utf8_path<'p>(what: &str, path: &'p Path) -> Result<&'p str, ToolError> {
    path.to_str().ok_or_else(|| ToolError::Failed {
        what: what.into(),
        detail: format!("the path is not UTF-8: {}", path.display()),
    })
}

/// The largest readings file orq reads (item 049).
const READINGS_MAX: u64 = 65_536;

impl shipmaster_core::DraftTree for GitCli {
    fn main_checkout(&self) -> Result<PathBuf, ToolError> {
        let entries = shipmaster_core::Worktrees::list(self)?;
        entries
            .first()
            .map(|entry| entry.path().to_owned())
            .ok_or_else(|| ToolError::Failed {
                what: "git worktree list".into(),
                detail: "git listed no worktree".into(),
            })
    }

    fn add_detached(&self, path: &Path) -> Result<(), ToolError> {
        const WHAT: &str = "git worktree add";
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: format!("{} already exists", path.display()),
            });
        }
        let shown = utf8_path(WHAT, path)?;
        self.stdout(WHAT, &["worktree", "add", "--detach", "--", shown, "HEAD"])
            .map(|_| ())
    }

    fn head_at(&self, path: &Path) -> Result<String, ToolError> {
        self.at(path).head()
    }

    /// Item 050: `git rev-parse --absolute-git-dir` in `path`.
    fn git_dir_at(&self, path: &Path) -> Result<Option<PathBuf>, ToolError> {
        const WHAT: &str = "git rev-parse";
        let stdout = self
            .at(path)
            .stdout(WHAT, &["rev-parse", "--absolute-git-dir"])?;
        let text = String::from_utf8(stdout).map_err(|_| ToolError::Failed {
            what: WHAT.into(),
            detail: "the git dir git printed is not UTF-8".into(),
        })?;
        let text = text.trim_end_matches(['\n', '\r']);
        if text.is_empty() {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: "git printed no git dir".into(),
            });
        }
        Ok(Some(PathBuf::from(text)))
    }

    fn parents_at(&self, path: &Path) -> Result<Vec<String>, ToolError> {
        const WHAT: &str = "git rev-list";
        let stdout = self
            .at(path)
            .stdout(WHAT, &["rev-list", "--parents", "-n", "1", "HEAD"])?;
        let text = String::from_utf8(stdout).map_err(|_| ToolError::Failed {
            what: WHAT.into(),
            detail: "the commit ids are not UTF-8".into(),
        })?;
        Ok(text.split_whitespace().skip(1).map(str::to_owned).collect())
    }

    fn changed_at(&self, path: &Path) -> Result<Vec<String>, ToolError> {
        self.at(path).changed_paths()
    }

    fn readings(&self, path: &Path) -> Result<Option<String>, ToolError> {
        let file = path.join(shipmaster_core::READINGS_FILE);
        let failed = |detail: String| ToolError::Failed {
            what: shipmaster_core::READINGS_FILE.into(),
            detail,
        };
        let meta = match std::fs::symlink_metadata(&file) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failed(format!("cannot read {}: {e}", file.display()))),
        };
        if !meta.is_file() {
            return Err(failed(format!("{} is not a regular file", file.display())));
        }
        if meta.len() > READINGS_MAX {
            return Err(failed(format!(
                "{} is larger than {READINGS_MAX} bytes",
                file.display()
            )));
        }
        let bytes = std::fs::read(&file)
            .map_err(|e| failed(format!("cannot read {}: {e}", file.display())))?;
        if bytes.len() as u64 > READINGS_MAX {
            return Err(failed(format!(
                "{} is larger than {READINGS_MAX} bytes",
                file.display()
            )));
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| failed(format!("{} is not UTF-8", file.display())))
    }

    fn stage_at(&self, path: &Path, start: &str) -> Result<Vec<String>, ToolError> {
        let draft = self.at(path);
        draft.stdout("git add", &["add", "-A"])?;
        const WHAT: &str = "git diff";
        let stdout = draft.stdout(
            WHAT,
            &[
                "diff",
                "--cached",
                "--raw",
                "-z",
                "--no-renames",
                start,
                "--",
            ],
        )?;
        let records = records(WHAT, &stdout)?;
        let mut paths = Vec::new();
        let mut pairs = records.chunks(2);
        for pair in &mut pairs {
            let [meta, path] = pair else {
                return Err(ToolError::Failed {
                    what: WHAT.into(),
                    detail: format!("unexpected record: {pair:?}"),
                });
            };
            let mut modes = meta.trim_start_matches(':').split(' ').take(2);
            if modes.any(|mode| mode == "160000") {
                return Err(ToolError::Failed {
                    what: "draft".into(),
                    detail: format!("the draft changed the submodule {path}"),
                });
            }
            paths.push(path.clone());
        }
        Ok(sorted(paths))
    }

    fn lay_over(
        &self,
        from: &Path,
        start: &str,
        to: &Path,
        excludes: &[String],
    ) -> Result<Vec<String>, ToolError> {
        const DIFF: &str = "git diff";
        const APPLY: &str = "git apply";
        let mut args: Vec<String> = [
            "diff",
            "--cached",
            "--binary",
            "--no-renames",
            start,
            "--",
            ".",
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
        args.extend(
            excludes
                .iter()
                .map(|path| format!(":(exclude,literal){path}")),
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let patch = self.at(from).stdout(DIFF, &args)?;
        if patch.is_empty() {
            return Ok(Vec::new());
        }
        let target = self.at(to);
        let output = target.run_full(APPLY, &["apply", "--3way"], &[], Some(&patch))?;
        let conflicts = target
            .stdout(
                DIFF,
                &["diff", "--name-only", "--diff-filter=U", "-z", "--"],
            )
            .and_then(|stdout| records(DIFF, &stdout))
            .map(sorted);
        if output.status.success() {
            return conflicts;
        }
        match conflicts {
            Ok(conflicts) if !conflicts.is_empty() => Ok(conflicts),
            // A deadline on the conflict listing is that listing's own timeout; item 096: so
            // is a cancel.
            Err(own @ (ToolError::TimedOut { .. } | ToolError::Cancelled { .. })) => Err(own),
            _ => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stderr = stderr.trim();
                let detail = if stderr.is_empty() {
                    match output.status.code() {
                        Some(code) => format!("exit {code}"),
                        None => "ended by a signal".to_owned(),
                    }
                } else {
                    stderr.to_owned()
                };
                Err(ToolError::Failed {
                    what: APPLY.into(),
                    detail,
                })
            }
        }
    }

    fn remove_forced(&self, path: &Path) -> Result<(), ToolError> {
        const WHAT: &str = "git worktree remove";
        let shown = utf8_path(WHAT, path)?;
        self.stdout(WHAT, &["worktree", "remove", "--force", "--", shown])?;
        // Only an empty parent goes: `remove_dir` never removes a folder that holds anything.
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        Ok(())
    }
}

/// Item 104: the history of a local base branch, for `shipmaster item check`. It writes
/// nothing.
impl shipmaster_core::BaseHistory for GitCli {
    fn has_file(&self, base: &str, path: &str) -> Result<bool, ToolError> {
        const WHAT: &str = "git ls-tree";
        // As `file_at`: a path outside the project is refused before git runs.
        if path.is_empty()
            || path.starts_with('/')
            || path.split('/').any(|part| part == "." || part == "..")
        {
            return Err(ToolError::Failed {
                what: WHAT.into(),
                detail: format!("path \"{}\" is not inside the project", path.escape_debug()),
            });
        }
        let tree = format!("refs/heads/{base}");
        let stdout = self.stdout(WHAT, &["ls-tree", "-z", "--full-tree", &tree, "--", path])?;
        // `<mode> SP <type> SP <object> TAB <name>`, each entry ended by NUL.
        Ok(stdout.split(|byte| *byte == 0).any(|entry| {
            let entry = String::from_utf8_lossy(entry);
            entry
                .split_once('\t')
                .is_some_and(|(head, name)| name == path && head.split(' ').nth(1) == Some("blob"))
        }))
    }

    fn commits_after(&self, base: &str, anchor: &str) -> Result<Option<u32>, ToolError> {
        // Only 7 to 64 hex digits reach git, so no argument can start with `-`.
        if !(7..=64).contains(&anchor.len()) || !anchor.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let what = "git rev-parse";
        let object = format!("{anchor}^{{commit}}");
        let output = self.run(what, &["rev-parse", "--verify", "--quiet", &object])?;
        let commit = match output.status.code() {
            Some(0) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            Some(1) => return Ok(None),
            _ => {
                return Err(ToolError::Failed {
                    what: what.into(),
                    detail: ended(&output),
                });
            }
        };
        if !(7..=64).contains(&commit.len()) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let tip = format!("refs/heads/{base}");
        let what = "git merge-base";
        let output = self.run(what, &["merge-base", "--is-ancestor", &commit, &tip])?;
        match output.status.code() {
            Some(0) => {}
            Some(1) => return Ok(None),
            _ => {
                return Err(ToolError::Failed {
                    what: what.into(),
                    detail: ended(&output),
                });
            }
        }
        let what = "git rev-list";
        let range = format!("{commit}..{tip}");
        let stdout = self.stdout(
            what,
            &[
                "rev-list",
                "--count",
                &range,
                "--",
                ":(top)",
                ":(top,exclude)docs",
            ],
        )?;
        let text = String::from_utf8_lossy(&stdout);
        text.trim()
            .parse::<u32>()
            .map(Some)
            .map_err(|_| ToolError::Failed {
                what: what.into(),
                detail: format!("git printed no count: {}", text.trim()),
            })
    }
}
