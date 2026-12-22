//! `shipmaster item check <project> <id> [--json]` (item 103): the ready card of one item
//! file. It reads, so it runs inside an agent session; it writes nothing.
//! `shipmaster item new <project> <id> <slug> [--json]` (item 105): a new item file in the
//! house form; it writes, so it is refused inside an agent session.
//! `shipmaster item ready <project> <id> [--json]` (item 106): moves a ready card's entry to
//! the end of `now` in the queue file; it writes, so it is refused inside an agent session.

use std::process::ExitCode;

const ITEM_USAGE: &str = "shipmaster: usage: shipmaster item check <project> <id> [--json]";
const ITEM_NEW_USAGE: &str =
    "shipmaster: usage: shipmaster item new <project> <id> <slug> [--json]";
const ITEM_READY_USAGE: &str = "shipmaster: usage: shipmaster item ready <project> <id> [--json]";

/// `item`'s subcommand by item 105's choice 12 (item 106's choice 17): the first word after
/// `item` that does not start with `-`, when it is `new` or `ready`; else `check`.
pub(crate) fn sub<T: AsRef<[u8]>>(args: &[T]) -> &'static str {
    match args
        .iter()
        .map(AsRef::as_ref)
        .find(|arg| arg.first() != Some(&b'-'))
    {
        Some(b"new") => "new",
        Some(b"ready") => "ready",
        _ => "check",
    }
}

pub(crate) fn item(args: &[String]) -> ExitCode {
    let json = args.iter().any(|arg| arg == "--json");
    let sub = sub(args);
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--json" {
            continue;
        } else if arg.starts_with('-') {
            return usage_of(sub, json);
        } else {
            positional.push(arg.as_str());
        }
    }
    match sub {
        "new" => return item_new(&positional, json),
        "ready" => return item_ready(&positional, json),
        _ => {}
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

fn item_ready(positional: &[&str], json: bool) -> ExitCode {
    let ["ready", project, id] = positional[..] else {
        return ready_usage(json);
    };
    if !crate::is_item_id(id) || !shipmaster_app::item::is_project_name(project) {
        return ready_usage(json);
    }
    let env = shipmaster_app::rules::Environment::read();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let rule = shipmaster_platform::data_rule();
    let vars = crate::home_vars();
    let ready = match shipmaster_app::item::ready(project, id, &env, rule, &vars, &cwd) {
        Ok(ready) => ready,
        Err(refusal) => return crate::refuse("item ready", json, &refusal),
    };
    if json {
        crate::show_json(&shipmaster_app::json::item_ready_document(&ready));
    } else {
        crate::show(ready);
    }
    ExitCode::SUCCESS
}

/// The usage line of `item`'s subcommand `sub`.
pub(crate) fn usage_of(sub: &str, json: bool) -> ExitCode {
    match sub {
        "new" => new_usage(json),
        "ready" => crate::usage_error("item ready", json, ITEM_READY_USAGE),
        _ => usage(json),
    }
}

fn ready_usage(json: bool) -> ExitCode {
    usage_of("ready", json)
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("item check", json, ITEM_USAGE)
}

fn new_usage(json: bool) -> ExitCode {
    crate::usage_error("item new", json, ITEM_NEW_USAGE)
}
