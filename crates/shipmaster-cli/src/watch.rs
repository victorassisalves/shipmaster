//! `orq watch <file> <project> <id> [--json] [--after=<cursor>] [--limit=<n>] [--follow]`
//! (item 117): an item's agent events, a page at a time, read without writing; `--follow`
//! prints them as JSON lines until the run ends.

use shipmaster_app::watch::{WATCH_LIMIT, WATCH_LIMIT_MAX};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const WATCH_USAGE: &str = "shipmaster: usage: shipmaster watch <file> <project> <id> [--json] [--after=<cursor>] [--limit=<n>] [--follow]";

/// `--limit`'s value: digits only, 1 to `WATCH_LIMIT_MAX`.
fn limit_value(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse()
        .ok()
        .filter(|n| (1..=WATCH_LIMIT_MAX).contains(n))
}

pub(crate) fn watch(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let (mut follow, mut after, mut limit) = (None, None, None);
    let mut positional = Vec::new();
    for arg in args {
        let flag = if arg == "--json" {
            Ok(())
        } else if arg == "--follow" {
            crate::once(&mut follow, Some(()))
        } else if let Some(value) = arg.strip_prefix("--after=") {
            crate::once(&mut after, shipmaster_app::watch::cursor(value))
        } else if let Some(value) = arg.strip_prefix("--limit=") {
            crate::once(&mut limit, limit_value(value))
        } else if arg.starts_with('-') {
            Err(())
        } else {
            positional.push(arg.as_str());
            Ok(())
        };
        if flag.is_err() {
            return usage(json);
        }
    }
    let (typed, project, item) = match positional[..] {
        [file, project, item] => (Some(file), project, item),
        [project, item] => (None, project, item),
        _ => return usage(json),
    };
    if !crate::is_item_id(item) || (follow.is_some() && (json || limit.is_some())) {
        return usage(json);
    }
    // Item 153: with two words, the installation queue; never the list (choice 9).
    let (file, installation) = match typed {
        Some(file) => (PathBuf::from(file), false),
        None => match crate::found_file("watch", json, false) {
            Ok(Some(found)) => (found.file, found.installation),
            Ok(None) => return usage(json),
            Err(code) => return code,
        },
    };
    let (file, after) = (file.as_path(), after.unwrap_or(0));
    if follow.is_some() {
        let mut emit = |event: &serde_json::Value| {
            let mut stdout = std::io::stdout().lock();
            // A closed stdout ends the follow (choice 13).
            writeln!(stdout, "{event}").is_ok() && stdout.flush().is_ok()
        };
        return match shipmaster_app::watch::follow_at(
            file,
            installation,
            project,
            item,
            after,
            &mut emit,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(refusal) => crate::refuse("watch", false, &refusal),
        };
    }
    let page = match shipmaster_app::watch::watch_at(
        file,
        installation,
        project,
        item,
        after,
        limit.unwrap_or(WATCH_LIMIT),
    ) {
        Ok(page) => page,
        Err(refusal) => return crate::refuse("watch", json, &refusal),
    };
    if json {
        crate::show_json(&shipmaster_app::json::watch_document(&page));
    } else {
        let text = shipmaster_app::watch::watch_text_at(file, installation, project, item, &page);
        crate::show(text.trim_end_matches('\n'));
    }
    ExitCode::SUCCESS
}

fn usage(json: bool) -> ExitCode {
    crate::usage_error("watch", json, WATCH_USAGE)
}
