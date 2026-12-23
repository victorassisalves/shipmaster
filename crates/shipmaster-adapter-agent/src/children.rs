//! Item 030: the queue's children, each `orq run` in its own process group with its output
//! appended to its log.
use shipmaster_core::{ChildExit, ChildRequest, Children, ToolError};
use shipmaster_platform::OpenFlags;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};

/// The children `orq queue` started (item 030). It never signals, kills or waits on a child
/// in its `Drop`.
pub struct ChildProcesses {
    program: PathBuf,
    children: Mutex<HashMap<u32, (Child, File)>>,
}

impl ChildProcesses {
    /// Holds it; starts nothing. `program`: the orq program, absolute.
    pub fn new(program: &Path) -> ChildProcesses {
        Self {
            program: program.into(),
            children: Mutex::new(HashMap::new()),
        }
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    fn children(&self) -> MutexGuard<'_, HashMap<u32, (Child, File)>> {
        self.children
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn failed(detail: String) -> ToolError {
    ToolError::Failed {
        what: "child".into(),
        detail,
    }
}

impl ChildProcesses {
    /// Item 143: `<program> queue <file>` in its own process group, its output appended to
    /// `log` (`<file>.orq/queue.log`), in `/`; kept by its pid for `try_wait`.
    pub fn spawn_queue(&self, file: &Path, log: &Path) -> Result<u32, ToolError> {
        self.spawn_queue_of(Some(file), log)
    }

    /// Item 161: `spawn_queue`; with no `file`, `<program> queue` for the installation queue,
    /// which the child finds through the environment it inherits.
    pub fn spawn_queue_of(&self, file: Option<&Path>, log: &Path) -> Result<u32, ToolError> {
        let folder = log.parent().unwrap_or(Path::new("/"));
        shipmaster_platform::links::real_root(folder).map_err(failed)?;
        let mut args = vec![std::ffi::OsString::from("queue")];
        args.extend(file.map(std::ffi::OsString::from));
        self.launch(folder, log, &args, Path::new("/"), "shipmaster start")
    }

    /// The private log folder, the log opened for append, its start line, then the child.
    fn launch(
        &self,
        folder: &Path,
        log: &Path,
        args: &[std::ffi::OsString],
        cwd: &Path,
        by: &str,
    ) -> Result<u32, ToolError> {
        // 1. The log folder.
        match shipmaster_platform::create_private_dir(folder) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(format!("cannot create {}: {e}", folder.display()))),
        }
        match fs::symlink_metadata(folder) {
            Ok(meta) if meta.is_dir() => {}
            _ => return Err(failed(format!("{} is not a folder", folder.display()))),
        }
        // 2. The log.
        let shown = log.display();
        let not_regular = || failed(format!("cannot open {shown}: not a regular file"));
        match fs::symlink_metadata(log) {
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(failed(format!("cannot open {shown}: {e}"))),
        }
        let flags = OpenFlags {
            private: true,
            no_follow: true,
            ..OpenFlags::default()
        };
        let mut file: File =
            shipmaster_platform::open(OpenOptions::new().create(true).append(true), log, flags)
                .map_err(|e| {
                    if shipmaster_platform::links::is_loop(&e) {
                        not_regular()
                    } else {
                        failed(format!("cannot open {shown}: {e}"))
                    }
                })?;
        match file.metadata() {
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) => return Err(failed(format!("cannot open {shown}: {e}"))),
        }
        // 3. The start line.
        let words: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        // One write per line: an append of its own, never mixed with another start's.
        let line = format!(
            "{by}: starting {} {}\n",
            self.program.display(),
            words.join(" ")
        );
        file.write_all(line.as_bytes())
            .map_err(|e| failed(format!("cannot write {shown}: {e}")))?;
        // 4. The child.
        let start = file
            .try_clone()
            .and_then(|out| Ok((out, file.try_clone()?)))
            .and_then(|(out, err)| {
                let mut command = Command::new(&self.program);
                command
                    .args(args)
                    .current_dir(cwd)
                    .stdin(Stdio::null())
                    .stdout(out)
                    .stderr(err)
                    .env("GIT_TERMINAL_PROMPT", "0");
                shipmaster_platform::own_group(&mut command)?;
                command.spawn()
            });
        let child = match start {
            Ok(child) => child,
            Err(e) => {
                let _ = file.write_all(format!("{by}: cannot start: {e}\n").as_bytes());
                return Err(failed(format!(
                    "cannot start {} in {}: {e}",
                    self.program.display(),
                    cwd.display()
                )));
            }
        };
        // 5. Kept by its pid.
        let pid = child.id();
        self.children().insert(pid, (child, file));
        Ok(pid)
    }
}

impl Children for ChildProcesses {
    fn spawn(&self, request: &ChildRequest) -> Result<u32, ToolError> {
        let log = request.log();
        let logs = log.parent().unwrap_or(Path::new("/"));
        if let Some(queue) = logs.parent() {
            shipmaster_platform::links::real_root(queue).map_err(failed)?;
        }
        self.launch(
            logs,
            log,
            &request.args(),
            request.path(),
            "shipmaster queue",
        )
    }

    fn try_wait(&self, pid: u32) -> Result<Option<ChildExit>, ToolError> {
        let mut children = self.children();
        let Some((child, _)) = children.get_mut(&pid) else {
            return Err(failed(format!("no child with pid {pid}")));
        };
        match child.try_wait() {
            Ok(None) => Ok(None),
            Ok(Some(status)) => {
                let exit = match status.code() {
                    Some(code) => ChildExit::Code(code),
                    None => {
                        ChildExit::Signal(shipmaster_platform::exit_signal(&status).unwrap_or(0))
                    }
                };
                // The log's own handle, the one the child wrote to; an error is ignored.
                if let Some((_, mut log)) = children.remove(&pid) {
                    let line = format!("shipmaster queue: pid {pid} ended with {exit}\n");
                    let _ = log.write_all(line.as_bytes());
                }
                Ok(Some(exit))
            }
            Err(e) => {
                children.remove(&pid);
                Err(failed(format!("cannot wait for pid {pid}: {e}")))
            }
        }
    }
}
