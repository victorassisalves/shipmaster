//! `shipmaster close <file> <project> <id>... --from-report|--pr=<number>` (item 134): a
//! person records old items as delivered, one `closed` row each in the project's journal.

use std::path::PathBuf;
use std::process::ExitCode;

const CLOSE_USAGE: &str =
    "shipmaster: usage: shipmaster close <file> <project> <id>... --from-report|--pr=<number>";

/// `--pr`'s value: 1 to 9 ASCII digits, the first not `0`.
fn pr_value(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    if !(1..=9).contains(&bytes.len()) || bytes[0] == b'0' || !bytes.iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    text.parse().ok()
}

pub(crate) fn close(args: &[String]) -> ExitCode {
    let (mut from_report, mut pr) = (None, None);
    let mut positional = Vec::new();
    for arg in args {
        let flag = if arg == "--from-report" {
            crate::once(&mut from_report, Some(()))
        } else if let Some(value) = arg.strip_prefix("--pr=") {
            crate::once(&mut pr, pr_value(value))
        } else if arg.starts_with('-') {
            Err(())
        } else {
            positional.push(arg.as_str());
            Ok(())
        };
        if flag.is_err() {
            return usage();
        }
    }
    if from_report.is_some() == pr.is_some() {
        return usage();
    }
    // Item 161 (choice 4): the first word is the file unless it is a project name; then the
    // file is the installation queue's.
    let (typed, project, given) = match &positional[..] {
        [first, given @ ..] if shipmaster_app::item::is_project_name(first) => {
            (None, *first, given)
        }
        [file, project, given @ ..] => (Some(*file), *project, given),
        _ => return usage(),
    };
    if given.is_empty() || !given.iter().all(|id| crate::is_item_id(id)) {
        return usage();
    }
    let mut ids: Vec<&str> = Vec::new();
    for id in given {
        if !ids.contains(id) {
            ids.push(id);
        }
    }
    if pr.is_some() && ids.len() != 1 {
        return usage();
    }
    let file = match typed {
        Some(file) => PathBuf::from(file),
        None => match crate::installed("close", false) {
            Ok(Some(file)) => file,
            Ok(None) => return usage(),
            Err(code) => return code,
        },
    };
    let env = shipmaster_app::rules::Environment::read();
    match shipmaster_app::close::close(&file, project, &ids, pr, &env) {
        Ok(text) => {
            crate::show(text);
            ExitCode::SUCCESS
        }
        Err(refusal) => crate::refuse("close", false, &refusal),
    }
}

pub(crate) fn usage() -> ExitCode {
    crate::usage_error("close", false, CLOSE_USAGE)
}
