//! `shipmaster item check <project> <id> [--json]` (item 103): the ready card of one item
//! file. It reads, so it runs inside an agent session; it writes nothing.
//! `shipmaster item new <project> <id> <slug> [--json]` (item 105): a new item file in the
//! house form; it writes, so it is refused inside an agent session.

use std::process::ExitCode;

const ITEM_USAGE: &str = "shipmaster: usage: shipmaster item check <project> <id> [--json]";
const ITEM_NEW_USAGE: &str =
    "shipmaster: usage: shipmaster item new <project> <id> <slug> [--json]";

/// Item 105 choice 12: whether the first word after `item` that does not start with `-` is
/// `new`.
pub(crate) fn is_new<T: AsRef<[u8]>>(args: &[T]) -> bool {
    args.iter()
        .map(AsRef::as_ref)
        .find(|arg| arg.first() != Some(&b'-'))
        == Some(b"new".as_slice())
}

pub(crate) fn item(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let new = is_new(args);
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--json" {
            continue;
        } else if arg.starts_with('-') {
            return usage_of(new, json);
        } else {
            positional.push(arg.as_str());
        }
    }
    if new {
        return item_new(&positional, json);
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

fn item_new(positional: &[&str], json: bool) -> ExitCode {
    let ["new", project, id, slug] = positional[..] else {
        return new_usage(json);
    };
    if !crate::is_item_id(id) || !shipmaster_app::item::is_slug(slug) {
        return new_usage(json);
    }
    let env = shipmaster_app::rules::Environment::read();
    let new = match shipmaster_app::item::new(project, id, slug, &env) {
        Ok(new) => new,
        Err(refusal) => return crate::refuse("item new", json, &refusal),
    };
    if json {
        crate::show_json(&shipmaster_app::json::item_new_document(&new));
    } else {
        crate::show(new);
    }
    ExitCode::SUCCESS
}

/// The usage line of `item new` when `new` is set, else that of `item check`.
pub(crate) fn usage_of(new: bool, json: bool) -> ExitCode {
    if new { new_usage(json) } else { usage(json) }
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("item check", json, ITEM_USAGE)
}

fn new_usage(json: bool) -> ExitCode {
    crate::usage_error("item new", json, ITEM_NEW_USAGE)
}
