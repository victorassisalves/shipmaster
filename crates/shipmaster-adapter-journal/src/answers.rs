//! Item 069: the answers file of one queue file, `<folder>/answers.jsonl`: one JSON line per
//! answer, append-only. `orq answer` appends under an exclusive OS lock, taken with
//! `try_lock`; readers take no lock, open only a regular file and skip a line they cannot
//! read, a torn last line included.

use serde_json::{Value, json};
use shipmaster_core::{
    PENDING_ANSWERS_FILE, PendingAnswer, PendingAnswerStore, PendingChoice, PendingNote, Timestamp,
    ToolError,
};
use shipmaster_platform::OpenFlags;
use std::fs::{self, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// The line's schema version.
const VERSION: u64 = 1;
/// Item 145: the version of a line with a note.
const NOTE_VERSION: u64 = 2;

/// The answers file `<folder>/answers.jsonl` (item 069).
pub struct AnswerFiles {
    folder: PathBuf,
}

impl AnswerFiles {
    /// Holds it; touches nothing. `folder`: `QueueSpec::folder()`.
    pub fn new(folder: &Path) -> AnswerFiles {
        Self {
            folder: folder.into(),
        }
    }

    fn path(&self) -> PathBuf {
        self.folder.join(PENDING_ANSWERS_FILE)
    }
}

fn failed(detail: String) -> ToolError {
    ToolError::Failed {
        what: "answers".into(),
        detail,
    }
}

/// The answer a line holds, when it is one orq can read.
fn answer(line: &[u8]) -> Option<PendingAnswer> {
    let text = std::str::from_utf8(line).ok()?;
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    let version = object.get("v").and_then(Value::as_u64)?;
    if version != VERSION && version != NOTE_VERSION {
        return None;
    }
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| id.matches('/').count() >= 2)?;
    let choice = object
        .get("choice")
        .and_then(Value::as_str)
        .and_then(PendingChoice::parse)?;
    let at = object
        .get("at")
        .and_then(Value::as_str)
        .and_then(Timestamp::parse)?;
    let at_row = match object.get("at_row")? {
        Value::Null => None,
        Value::String(text) => Some(Timestamp::parse(text)?),
        _ => return None,
    };
    // Item 146: a verdict names the report it judged; a `judged` that is no text names none.
    let judged = object.get("judged").and_then(Value::as_str);
    let answer = PendingAnswer::new(id, at_row, choice, at).with_judged(judged);
    if version == VERSION {
        return Some(answer);
    }
    // Item 145: a version 2 line has a note, a text or null.
    match object.get("note")? {
        Value::Null => Some(answer),
        Value::String(text) => Some(answer.with_note(PendingNote::new(text).ok()?)),
        _ => None,
    }
}

/// The line of `answer`, ended by `\n`.
fn line(answer: &PendingAnswer) -> String {
    // Item 146: a verdict always writes a version 2 line, with the report it judged.
    if answer.choice().is_verdict() {
        return format!(
            "{}\n",
            json!({
                "v": NOTE_VERSION,
                "id": answer.id(),
                "at_row": answer.at_row().map(|at| at.to_string()),
                "choice": answer.choice().name(),
                "at": answer.at().to_string(),
                "note": answer.note().map(PendingNote::text),
                "judged": answer.judged(),
            })
        );
    }
    if let Some(note) = answer.note() {
        return format!(
            "{}\n",
            json!({
                "v": NOTE_VERSION,
                "id": answer.id(),
                "at_row": answer.at_row().map(|at| at.to_string()),
                "choice": answer.choice().name(),
                "at": answer.at().to_string(),
                "note": note.text(),
            })
        );
    }
    format!(
        "{}\n",
        json!({
            "v": VERSION,
            "id": answer.id(),
            "at_row": answer.at_row().map(|at| at.to_string()),
            "choice": answer.choice().name(),
            "at": answer.at().to_string(),
        })
    )
}

/// Where the part of the file after its last `\n` starts (0 when it has none), read
/// backwards from `len`.
fn tail_start(file: &fs::File, len: u64) -> std::io::Result<u64> {
    let mut end = len;
    let mut chunk = [0u8; 4096];
    while end > 0 {
        let start = end.saturating_sub(chunk.len() as u64);
        let part = &mut chunk[..(end - start) as usize];
        shipmaster_platform::read_exact_at(file, part, start)?;
        if let Some(at) = part.iter().rposition(|b| *b == b'\n') {
            return Ok(start + at as u64 + 1);
        }
        end = start;
    }
    Ok(0)
}

impl AnswerFiles {
    /// `answers.jsonl` opened to append, made when missing with its folder, and locked.
    fn open_locked(&self) -> Result<fs::File, ToolError> {
        let folder = &self.folder;
        match shipmaster_platform::create_private_dir(folder) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Err(failed(format!("cannot create {}: {e}", folder.display())));
            }
        }
        shipmaster_platform::links::real_root(folder).map_err(failed)?;
        let path = self.path();
        let shown = path.display();
        let cannot_open = |e: std::io::Error| failed(format!("cannot open {shown}: {e}"));
        let not_regular = || failed(format!("cannot open {shown}: not a regular file"));
        let link = || {
            failed(format!(
                "cannot open {shown}: {PENDING_ANSWERS_FILE} is a symlink"
            ))
        };
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(link()),
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(cannot_open(e)),
        }
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        let file = shipmaster_platform::links::open(
            &mut options,
            folder,
            PENDING_ANSWERS_FILE,
            OpenFlags {
                private: true,
                ..OpenFlags::default()
            },
        )
        .map_err(|refused| match refused {
            shipmaster_platform::links::Refused::Link(_) => link(),
            shipmaster_platform::links::Refused::Io(e) => cannot_open(e),
        })?;
        match file.metadata() {
            Ok(meta) if !meta.file_type().is_file() => return Err(not_regular()),
            Ok(_) => {}
            Err(e) => return Err(cannot_open(e)),
        }
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(failed(format!(
                    "{shown} is locked by another shipmaster answer"
                )));
            }
            Err(TryLockError::Error(e)) => {
                return Err(failed(format!("cannot lock {shown}: {e}")));
            }
        }
        Ok(file)
    }
}

impl PendingAnswerStore for AnswerFiles {
    fn answers(&self) -> Result<Vec<PendingAnswer>, ToolError> {
        let path = self.path();
        let shown = path.display();
        let cannot_read = |e: std::io::Error| failed(format!("cannot read {shown}: {e}"));
        // `O_NONBLOCK`: a FIFO opened for reading never makes the reader wait.
        let non_blocking = OpenFlags {
            non_blocking: true,
            ..OpenFlags::default()
        };
        let file =
            match shipmaster_platform::open(OpenOptions::new().read(true), &path, non_blocking) {
                Ok(file) => file,
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => return Err(cannot_read(e)),
            };
        match file.metadata() {
            Ok(meta) if meta.file_type().is_file() => {}
            Ok(_) => return Err(failed(format!("{shown} is not a regular file"))),
            Err(e) => return Err(cannot_read(e)),
        }
        let mut bytes = Vec::new();
        (&file).read_to_end(&mut bytes).map_err(cannot_read)?;
        let mut lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
        // The part after the last `\n` has no `\n`: it is not read.
        lines.pop();
        Ok(lines.into_iter().filter_map(answer).collect())
    }

    fn append(&self, answer: &PendingAnswer) -> Result<(), ToolError> {
        // Item 164: an import that began since the command's first look ends the append,
        // after the lock is taken and before anything is written.
        let imported = || crate::imported_folder(&self.folder);
        let file = self.open_locked().map_err(|e| imported().unwrap_or(e))?;
        if let Some(refused) = imported() {
            let _ = file.unlock();
            return Err(refused);
        }
        let path = self.path();
        let shown = path.display();
        let cannot_write = |e: std::io::Error| failed(format!("cannot write {shown}: {e}"));
        let mut before = None;
        let written = (|| -> std::io::Result<()> {
            let len = file.metadata()?.len();
            before = Some(len);
            let mut bytes = Vec::new();
            if len > 0 {
                let mut last = [0u8; 1];
                shipmaster_platform::read_exact_at(&file, &mut last, len - 1)?;
                if last[0] != b'\n' {
                    let start = tail_start(&file, len)?;
                    let mut tail = vec![0u8; (len - start) as usize];
                    shipmaster_platform::read_exact_at(&file, &mut tail, start)?;
                    if self::answer(&tail).is_some() {
                        // A complete answer missing only its newline (a write
                        // killed before it ended) is cut, so it never becomes
                        // readable once this line ends it.
                        file.set_len(start)?;
                        before = Some(start);
                    } else {
                        // A torn last line stays one unreadable line of its own.
                        bytes.push(b'\n');
                    }
                }
            }
            bytes.extend_from_slice(line(answer).as_bytes());
            (&file).write_all(&bytes)?;
            file.sync_data()
        })();
        if written.is_err() {
            // A write cut short (a full disk, a file-size limit) must leave no
            // part of its line: a complete answer missing only its newline
            // would become readable once a later append ends that line.
            if let Some(len) = before {
                let _ = file.set_len(len);
                let _ = file.sync_data();
            }
        }
        let _ = file.unlock();
        written.map_err(cannot_write)
    }
}
