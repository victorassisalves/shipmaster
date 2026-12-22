//! `shipmaster item check <project> <id> [--json]` (item 103): the ready card of one item
//! file. It reads, so it runs inside an agent session; it writes nothing.
//! `shipmaster item new <project> <id> <slug> [--json]` (item 105): a new item file in the
//! house form; it writes, so it is refused inside an agent session.

use std::process::ExitCode;

const ITEM_USAGE: &str = "shipmaster: usage: shipmaster item check <project> <id> [--json]";
const ITEM_NEW_USAGE: &str =
    "shipmaster: usage: shipmaster item new <project> <id> <slug> [--json]";
const ITEM_READY_USAGE: &str = "shipmaster: usage: shipmaster item ready <project> <id> [--json]";

/// Which command `item`'s arguments name (item 105 choice 12, item 106 choice 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sub {
    Check,
    New,
    Ready,
}

/// The command named by the first word after `item` that does not start with `-`.
pub(crate) fn sub<T: AsRef<[u8]>>(args: &[T]) -> Sub {
    match args
        .iter()
        .map(AsRef::as_ref)
        .find(|arg| arg.first() != Some(&b'-'))
    {
        Some(b"new") => Sub::New,
        Some(b"ready") => Sub::Ready,
        _ => Sub::Check,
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
        Sub::New => return item_new(&positional, json),
        Sub::Ready => return item_ready(&positional, json),
        Sub::Check => {}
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

/// Item 106: `item ready <project> <id>`. Only here are `SHIPMASTER_HOME`, `HOME` and
/// `XDG_DATA_HOME` read for it (ADR-018 decision 2).
fn item_ready(positional: &[&str], json: bool) -> ExitCode {
    let ["ready", project, id] = positional[..] else {
        return ready_usage(json);
    };
    if !shipmaster_app::item::is_project_name(project) || !crate::is_item_id(id) {
        return ready_usage(json);
    }
    let vars = shipmaster_app::find::HomeVars {
        shipmaster_home: std::env::var_os("SHIPMASTER_HOME"),
        home: std::env::var_os("HOME"),
        xdg_data_home: std::env::var_os("XDG_DATA_HOME"),
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let env = shipmaster_app::rules::Environment::read();
    let rule = shipmaster_platform::data_rule();
    let ready = match shipmaster_app::item::ready(project, id, rule, &vars, &cwd, &env) {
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

/// The usage line of the command `sub` names.
pub(crate) fn usage_of(sub: Sub, json: bool) -> ExitCode {
    match sub {
        Sub::Check => usage(json),
        Sub::New => new_usage(json),
        Sub::Ready => ready_usage(json),
    }
}

fn ready_usage(json: bool) -> ExitCode {
    crate::usage_error("item ready", json, ITEM_READY_USAGE)
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("item check", json, ITEM_USAGE)
}

fn new_usage(json: bool) -> ExitCode {
    crate::usage_error("item new", json, ITEM_NEW_USAGE)
}
