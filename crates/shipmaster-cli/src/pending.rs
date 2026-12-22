//! `orq pending <file> [--json]` (item 053): what in a queue file waits for a person, with
//! the evidence a decision needs. It reads what `orq status` reads, writes nothing and never
//! fetches.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const PENDING_USAGE: &str = "shipmaster: usage: shipmaster pending <file> [--json]";

pub(crate) fn pending(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--json" {
            continue;
        } else if arg.starts_with('-') {
            return usage(json);
        } else {
            positional.push(arg.as_str());
        }
    }
    let (file, installation) = match positional[..] {
        [file] => (PathBuf::from(file), false),
        [] => match crate::found_file("pending", json, true) {
            Ok(Some(found)) => (found.file, found.installation),
            Ok(None) => return usage(json),
            Err(code) => return code,
        },
        _ => return usage(json),
    };
    let program = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .unwrap_or_else(|_| PathBuf::from("shipmaster"));
    let pending = match shipmaster_app::read::pending_at(&file, installation, &program) {
        Ok(pending) => pending,
        Err(refusal) => return crate::refuse("pending", json, &refusal),
    };
    let text = if json {
        serde_json::to_string_pretty(&shipmaster_app::json::pending_document(&pending))
            .unwrap_or_default()
    } else {
        pending.to_string()
    };
    let mut stdout = std::io::stdout().lock();
    // A closed pipe (`orq pending | head`) is not an error of the view.
    let _ = writeln!(stdout, "{text}");
    let _ = stdout.flush();
    ExitCode::SUCCESS
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("pending", json, PENDING_USAGE)
}
