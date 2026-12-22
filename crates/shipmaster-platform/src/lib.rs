//! The support layer of ADR-011: every OS-specific operation lives behind `cfg` in this
//! crate only, beside the portable command runner [`runner`], which has no `cfg`, and the
//! run's cancel token [`Cancel`] (item 081). On Unix each function does what the code it
//! replaced did; elsewhere each refuses with [`UNSUPPORTED`] or answers the safe value its
//! comment names.
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

use std::{
    ffi::OsStr,
    fs::{File, Metadata, OpenOptions},
    io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

#[cfg(unix)]
use std::{
    fs::{self, DirBuilder, Permissions},
    os::unix::{
        fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        process::{CommandExt, ExitStatusExt},
    },
    process::Stdio,
};

/// The platform rule for the installation data folder (item 153).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRule {
    MacOs,
    Xdg,
    Windows,
}

/// `MacOs` on macOS, `Xdg` on every other Unix, `Windows` elsewhere.
pub fn data_rule() -> DataRule {
    if cfg!(target_os = "macos") {
        DataRule::MacOs
    } else if cfg!(unix) {
        DataRule::Xdg
    } else {
        DataRule::Windows
    }
}

/// The text of every refusal on Windows before ADR-011's stage 2.
pub const UNSUPPORTED: &str = "not supported on Windows yet; use WSL";

/// Kind `Unsupported`, text [`UNSUPPORTED`].
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, UNSUPPORTED)
}

/// Item 101: one process of [`process_table`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessRow {
    pub pid: u32,
    /// The parent's pid; once the parent has exited, the process that adopted it.
    pub parent: u32,
    /// The start time `ps` prints (`lstart`, read as if it were UTC), in seconds. Two reads
    /// of one process may differ by a second, so one process is a pid whose `started`
    /// differs by at most 1: a pid used again by another process is told apart.
    pub started: u64,
    /// Exited and not yet reaped (`stat` starts with `Z`).
    pub zombie: bool,
}

/// Item 101: every process `/bin/ps -A -o pid=,ppid=,stat=,lstart=` lists, run with
/// `LC_ALL=C` and stdin and stderr null, one row per line; a line it cannot read is
/// skipped. `Err` when `ps` cannot start or exits non-zero. Not Unix: [`unsupported`].
pub fn process_table() -> io::Result<Vec<ProcessRow>> {
    #[cfg(unix)]
    {
        let out = Command::new("/bin/ps")
            .args(["-A", "-o", "pid=,ppid=,stat=,lstart="])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()?;
        if !out.status.success() {
            return Err(io::Error::other(format!(
                "/bin/ps ended with {}",
                out.status
            )));
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(process_row)
            .collect())
    }
    #[cfg(not(unix))]
    {
        Err(unsupported())
    }
}

/// One line of `ps`: pid, parent, stat, then the five words of `lstart`.
#[cfg(unix)]
fn process_row(line: &str) -> Option<ProcessRow> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let [pid, parent, stat, _weekday, month, day, time, year] = words.as_slice() else {
        return None;
    };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| name == month)? as u64
        + 1;
    let day: u64 = day.parse().ok()?;
    let year: u64 = year.parse().ok()?;
    let mut clock = time.split(':').map(|part| part.parse::<u64>().ok());
    let (Some(Some(hours)), Some(Some(minutes)), Some(Some(seconds)), None) =
        (clock.next(), clock.next(), clock.next(), clock.next())
    else {
        return None;
    };
    if !(1..=31).contains(&day) || year < 1970 || hours > 23 || minutes > 59 || seconds > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(ProcessRow {
        pid: pid.parse().ok()?,
        parent: parent.parse().ok()?,
        started: days * 86_400 + hours * 3600 + minutes * 60 + seconds,
        zombie: stat.starts_with('Z'),
    })
}

/// Days from 1970-01-01 to the date (`year` at least 1970, `month` 1 to 12): the
/// days-from-civil formula.
#[cfg(unix)]
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year / 400;
    let year_of_era = year - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// How [`open`] opens a file beyond its `OpenOptions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpenFlags {
    /// A file the open creates gets mode 0o600.
    pub private: bool,
    /// The open refuses a symlink at the last component (O_NOFOLLOW; see `links::is_loop`).
    pub no_follow: bool,
    /// The open never waits, on a FIFO for example (O_NONBLOCK).
    pub non_blocking: bool,
}

/// What [`signal_group`] sends: `Probe` is signal 0, which sends nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSignal {
    Probe,
    Term,
    Kill,
}

/// Opens `path` with `options` and `flags`. Not Unix: [`unsupported`].
pub fn open(options: &mut OpenOptions, path: &Path, flags: OpenFlags) -> io::Result<File> {
    #[cfg(unix)]
    {
        if flags.private {
            options.mode(0o600);
        }
        let mut custom = 0;
        if flags.no_follow {
            custom |= libc::O_NOFOLLOW;
        }
        if flags.non_blocking {
            custom |= libc::O_NONBLOCK;
        }
        if custom != 0 {
            options.custom_flags(custom);
        }
        options.open(path)
    }
    #[cfg(not(unix))]
    {
        let _ = (options, path, flags);
        Err(unsupported())
    }
}

/// Makes the folder `path` (not its parents) with mode 0o700. Not Unix: [`unsupported`].
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(unsupported())
    }
}

/// Sets the existing folder `path` to mode 0o700. Not Unix: [`unsupported`].
pub fn make_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(path, Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(unsupported())
    }
}

/// Whether any execute bit is set. Not Unix: `false` (not an executable).
pub fn is_executable(meta: &Metadata) -> bool {
    #[cfg(unix)]
    {
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

/// Whether both metadata name the same file (device and inode). Not Unix: [`unsupported`].
pub fn same_file(a: &Metadata, b: &Metadata) -> io::Result<bool> {
    #[cfg(unix)]
    {
        Ok(a.dev() == b.dev() && a.ino() == b.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        Err(unsupported())
    }
}

/// The file's hard link count. Not Unix: [`unsupported`].
pub fn link_count(meta: &Metadata) -> io::Result<u64> {
    #[cfg(unix)]
    {
        Ok(meta.nlink())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Err(unsupported())
    }
}

/// The file owner's user id. Not Unix: [`unsupported`].
pub fn owner(meta: &Metadata) -> io::Result<u32> {
    #[cfg(unix)]
    {
        Ok(meta.uid())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Err(unsupported())
    }
}

/// Fills `buf` from `offset` without moving the cursor. Not Unix: [`unsupported`].
pub fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        file.read_exact_at(buf, offset)
    }
    #[cfg(not(unix))]
    {
        let _ = (file, buf, offset);
        Err(unsupported())
    }
}

/// Writes all of `buf` at `offset` without moving the cursor. Not Unix: [`unsupported`].
pub fn write_all_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        file.write_all_at(buf, offset)
    }
    #[cfg(not(unix))]
    {
        let _ = (file, buf, offset);
        Err(unsupported())
    }
}

/// A temp folder with a short path: the canonical `/tmp`. Not Unix: [`unsupported`].
pub fn short_temp_dir() -> io::Result<PathBuf> {
    #[cfg(unix)]
    {
        fs::canonicalize("/tmp")
    }
    #[cfg(not(unix))]
    {
        Err(unsupported())
    }
}

/// Makes the child the leader of a new process group. Not Unix: [`unsupported`].
pub fn own_group(command: &mut Command) -> io::Result<()> {
    #[cfg(unix)]
    {
        command.process_group(0);
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = command;
        Err(unsupported())
    }
}

/// Sets the child's argument zero. Not Unix: [`unsupported`].
pub fn set_arg0(command: &mut Command, name: &OsStr) -> io::Result<()> {
    #[cfg(unix)]
    {
        command.arg0(name);
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (command, name);
        Err(unsupported())
    }
}

/// The signal that ended the process, if one did. Not Unix: `None`.
pub fn exit_signal(status: &ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        status.signal()
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

/// `/bin/kill -s <0, TERM or KILL> -- -<pgid>` with no standard streams; its status.
/// Not Unix: [`unsupported`].
pub fn signal_group(signal: GroupSignal, pgid: u32) -> io::Result<ExitStatus> {
    #[cfg(unix)]
    {
        let name = match signal {
            GroupSignal::Probe => "0",
            GroupSignal::Term => "TERM",
            GroupSignal::Kill => "KILL",
        };
        Command::new("/bin/kill")
            .args(["-s", name, "--", &format!("-{pgid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    }
    #[cfg(not(unix))]
    {
        let _ = (signal, pgid);
        Err(unsupported())
    }
}

/// True only when `/bin/kill -s 0 <pid>` ran and said "No such process"; any other result,
/// EPERM among them, counts as alive. Not Unix: `false` (alive).
pub fn no_such_process(pid: u32) -> bool {
    #[cfg(unix)]
    {
        Command::new("/bin/kill")
            .args(["-s", "0", &pid.to_string()])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .is_ok_and(|out| {
                !out.status.success()
                    && String::from_utf8_lossy(&out.stderr).contains("No such process")
            })
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// True when SIGHUP was inherited as ignored, as under `nohup`: a shell that sends itself
/// SIGHUP then lives and exits 0. Not Unix: `false`.
///
/// Frozen without a case of its own (L2): item 091's switch of `shipmaster-cli` calls it, and the
/// locked `crates/shipmaster-cli/tests/queue_signals.rs` pins it from then on.
pub fn hangup_ignored() -> bool {
    #[cfg(unix)]
    {
        Command::new("/bin/sh")
            .args(["-c", "kill -HUP $$"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(not(unix))]
    {
        false
    }
}

pub mod links;

/// Item 078: the portable command runner for git, gh and shipcraft; it has no `cfg`.
pub mod runner;

/// Item 078: `signal` to the one process `pid` (`Probe` sends nothing): on Unix
/// `/bin/kill -s <0, TERM or KILL> <pid>` with the standard streams null; elsewhere
/// `Err(unsupported())`.
pub fn signal_process(signal: GroupSignal, pid: u32) -> io::Result<ExitStatus> {
    #[cfg(unix)]
    {
        let name = match signal {
            GroupSignal::Probe => "0",
            GroupSignal::Term => "TERM",
            GroupSignal::Kill => "KILL",
        };
        Command::new("/bin/kill")
            .args(["-s", name, &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    }
    #[cfg(not(unix))]
    {
        let _ = (signal, pid);
        Err(unsupported())
    }
}

/// Item 081: a run's cancel and the run on a thread of its own.
pub mod cancel;
pub use cancel::{Cancel, Outcome, until_cancelled};
