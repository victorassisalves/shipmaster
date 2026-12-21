//! `shipmaster item check <project> <id> [--json]` (item 103): the ready card of one item
//! file. It reads, so it runs inside an agent session; it writes nothing.

use std::process::ExitCode;

const ITEM_USAGE: &str = "shipmaster: usage: shipmaster item check <project> <id> [--json]";

pub(crate) fn item(args: &[String]) -> ExitCode {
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
    let ["check", project, id] = positional[..] else {
        return usage(json);
    };
    if !crate::is_item_id(id) {
        return usage(json);
    }
    let check = match shipmaster_app::item::check(project, id) {
        Ok(check) => check,
        Err(refusal) => return crate::refuse("item check", json, &refusal),
    };
    if json {
        crate::show_json(&shipmaster_app::json::item_check_document(&check));
    } else {
        crate::show(check);
    }
    ExitCode::SUCCESS
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("item check", json, ITEM_USAGE)
}
