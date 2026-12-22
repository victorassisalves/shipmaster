//! Item 117: `orq watch`, an item's agent events as item 116 wrote them, read without
//! writing: a page after a cursor, with whether a run holds the item lock and each kept
//! session's state; `follow` reads again until the run ends.
use crate::read::read_queue;
use serde_json::{Value, json};
use shipmaster_adapter_agent::events::{ItemEvents, SessionSeen};
use shipmaster_adapter_journal::ItemLockFiles;
use shipmaster_core::{
    ItemLocks, Refusal, RefusalCode, Timestamp, ToolError, pending_shell_quote, refusal_arg as arg,
};
use std::{path::Path, time::Duration};

/// Item 117: the events a page holds when `--limit` is not given.
pub const WATCH_LIMIT: usize = 100;
/// Item 117: the most events a page holds.
pub const WATCH_LIMIT_MAX: usize = 1_000;
/// Item 117: how often `follow` reads the events again.
pub const FOLLOW_POLL: Duration = Duration::from_millis(500);

/// Item 117: one page of an item's events (the `shipmaster-watch` v1 document's values).
#[derive(Debug, Clone, PartialEq)]
pub struct WatchPage {
    pub events: Vec<Value>,
    /// The cursor to pass as `--after` for the next page.
    pub next: String,
    pub more: bool,
    /// A run holds the item lock.
    pub live: bool,
    pub dropped_before: Option<u64>,
    /// Each session of the kept events: `session`, `role`, `agent`, `model` and `state`.
    pub sessions: Vec<Value>,
}

/// Item 117: the `seq` a cursor `next` names; `None` for text that is no cursor.
pub fn cursor(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The queue file's path as its reader shows it.
fn shown(file: &Path) -> String {
    file.display().to_string().escape_debug().to_string()
}

/// Item 117: the page of `project`'s item `item` of the queue file `file` after the cursor
/// `after`, at most `limit` events (taken as 1 to `WATCH_LIMIT_MAX`). `item` is an item id;
/// the caller checks its form.
pub fn watch(
    file: &Path,
    project: &str,
    item: &str,
    after: u64,
    limit: usize,
) -> Result<WatchPage, Refusal> {
    watch_at(file, false, project, item, after, limit)
}

/// `watch` of `file`; `installation`: the installation queue, whose texts name no file and
/// quote the paths under its folder (item 153).
pub fn watch_at(
    file: &Path,
    installation: bool,
    project: &str,
    item: &str,
    after: u64,
    limit: usize,
) -> Result<WatchPage, Refusal> {
    let spec = read_queue(file)?;
    let f = shown(file);
    if !spec.projects().iter().any(|p| p.name() == project) {
        let names: Vec<&str> = spec.projects().iter().map(|p| p.name()).collect();
        return Err(Refusal::new(
            "shipmaster",
            &format!("project {project} is not in queue file {f}"),
            &format!(
                "shipmaster watch reads the events of a project the queue file names, and it names {}",
                names.join(", ")
            ),
            &format!("name one of its projects, or add {project} to the queue file"),
        )
        .with_kind(RefusalCode::WatchProjectUnknown)
        .with_arg(arg::FILE, &f)
        .with_arg(arg::PROJECT, project));
    }
    let folder = spec.folder();
    // Choice 9: the lock is probed before the events are read; a lock that cannot be read
    // is not live.
    let state = ItemLockFiles::new(&folder)
        .probe(project, item)
        .ok()
        .flatten();
    let live = state.as_ref().is_some_and(|s| s.held());
    let since = state
        .as_ref()
        .filter(|s| s.held())
        .and_then(|s| s.holder())
        .map(|h| h.since());
    let key = format!("{project}-{item}");
    let events = if installation {
        pending_shell_quote(&format!("{}.orq/events/{key}", file.display()))
    } else {
        format!("{f}.orq/events/{key}")
    };
    let page = ItemEvents::new(&folder, &key)
        .read(after, limit.clamp(1, WATCH_LIMIT_MAX))
        .map_err(|e| {
            let why = match e {
                ToolError::Failed { detail, .. } => detail,
                other => format!("{other:?}"),
            };
            Refusal::new(
                "shipmaster",
                &format!("the events of {project} {item} in {f} cannot be read"),
                &why,
                &format!(
                    "check {events}: shipmaster writes it during a --queue run and never follows a link there"
                ),
            )
            .with_kind(RefusalCode::EventsUnreadable)
            .with_arg(arg::FILE, &f)
            .with_arg(arg::PROJECT, project)
            .with_arg(arg::ITEM, item)
        })?;
    let next = page
        .events
        .last()
        .and_then(|e| e.get("seq"))
        .and_then(Value::as_u64)
        .unwrap_or(page.after)
        .to_string();
    let sessions = page
        .sessions
        .iter()
        .map(|seen| {
            let state = state_of(seen, &page.sessions, since);
            json!({
                "session": seen.session,
                "role": seen.role,
                "agent": seen.agent,
                "model": seen.model,
                "state": state,
            })
        })
        .collect();
    Ok(WatchPage {
        events: page.events,
        next,
        more: page.more,
        live,
        dropped_before: page.dropped_before,
        sessions,
    })
}

/// Choice 19: `ended`, `running` or `unknown`; `since` is the held lock's, when readable.
fn state_of(seen: &SessionSeen, all: &[SessionSeen], since: Option<Timestamp>) -> &'static str {
    if seen.ended {
        return "ended";
    }
    let newest = !all
        .iter()
        .any(|other| other.role == seen.role && other.session > seen.session);
    let started = Timestamp::parse(&seen.first_at);
    match (since, started) {
        (Some(since), Some(started)) if newest && started >= since => "running",
        _ => "unknown",
    }
}

/// Item 117: hands each event after `after` to `emit`, in order, reading again every
/// `FOLLOW_POLL`, until no run holds the item lock and no event is left, or `emit` returns
/// false.
pub fn follow(
    file: &Path,
    project: &str,
    item: &str,
    after: u64,
    emit: &mut dyn FnMut(&Value) -> bool,
) -> Result<(), Refusal> {
    follow_at(file, false, project, item, after, emit)
}

/// `follow` of `file`; `installation` as `watch_at` takes it (item 153).
pub fn follow_at(
    file: &Path,
    installation: bool,
    project: &str,
    item: &str,
    after: u64,
    emit: &mut dyn FnMut(&Value) -> bool,
) -> Result<(), Refusal> {
    let mut after = after;
    loop {
        let page = watch_at(file, installation, project, item, after, WATCH_LIMIT_MAX)?;
        for event in &page.events {
            if !emit(event) {
                return Ok(());
            }
        }
        after = cursor(&page.next).unwrap_or(after);
        if page.more {
            continue;
        }
        if !page.live {
            if page.events.is_empty() {
                return Ok(());
            }
            continue;
        }
        std::thread::sleep(FOLLOW_POLL);
    }
}

/// Item 117: the human view of `page` (not a contract).
pub fn watch_text(file: &Path, project: &str, item: &str, page: &WatchPage) -> String {
    watch_text_at(file, false, project, item, page)
}

/// `watch_text` of `file`; `installation`: its `more` line names no file (item 153).
pub fn watch_text_at(
    file: &Path,
    installation: bool,
    project: &str,
    item: &str,
    page: &WatchPage,
) -> String {
    let live = if page.live { "live" } else { "not live" };
    let mut lines = vec![format!("shipmaster watch {project} {item}: {live}")];
    if let Some(seq) = page.dropped_before {
        lines.push(format!("events before seq {seq} were dropped"));
    }
    for event in &page.events {
        let text = |key: &str| event.get(key).and_then(Value::as_str).unwrap_or("");
        let seq = event.get("seq").and_then(Value::as_u64).unwrap_or(0);
        lines.push(format!(
            "{seq} {} {} {} {}",
            text("at"),
            text("role"),
            text("kind"),
            text("summary")
        ));
    }
    if page.events.is_empty() {
        lines.push("no events".into());
    }
    if page.more {
        let file = if installation {
            String::new()
        } else {
            format!("{} ", shown(file))
        };
        lines.push(format!(
            "more: shipmaster watch {file}{project} {item} --after={}",
            page.next
        ));
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}
