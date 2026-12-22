//! Decoding argv (item 057): an argument that is not UTF-8 gets usage or a refusal, never a
//! panic. The program name is skipped without being decoded.

use crate::item::Sub;
use shipmaster_app::{Refusal, RefusalCode, refusal_arg};
use std::ffi::OsString;
use std::process::ExitCode;

const WHY: &str = "shipmaster reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8";
const NEXT: &str = "give that argument in UTF-8 (rename the file or folder if its name is not), then run shipmaster again";

/// The arguments after the program name, as text. When one is not UTF-8, the first such
/// argument decides, before anything is read or started: `Err` holds the exit code after
/// the usage line or the refusal is printed.
pub(crate) fn decode(args: impl IntoIterator<Item = OsString>) -> Result<Vec<String>, ExitCode> {
    let args: Vec<OsString> = args.into_iter().collect();
    let Some(bad) = args.iter().position(|arg| arg.to_str().is_none()) else {
        return Ok(args
            .into_iter()
            .map(|arg| arg.into_string().unwrap_or_default())
            .collect());
    };
    let command = if bad == 0 { None } else { args[0].to_str() };
    let arg = &args[bad];
    let flag = arg.as_encoded_bytes().first() == Some(&b'-');
    // Item 082: under `--json` of the commands that take it (item 103 adds `item`), usage
    // and the refusal are the `shipmaster-error` document.
    let json = matches!(
        command,
        Some("report" | "status" | "pending" | "answer" | "item")
    ) && args[1..]
        .iter()
        .any(|arg| arg.as_encoded_bytes() == b"--json");
    Err(match command {
        Some("run") if flag && !run_path_flag(arg.as_encoded_bytes()) => crate::usage(),
        Some("report") if flag => crate::report_usage(json),
        Some("status") if flag => crate::status_usage(json),
        Some("queue") if flag => crate::queue_usage(),
        Some("pending") if flag => crate::pending::usage(json),
        Some("answer") if flag => crate::answer::usage(json),
        Some("close") if flag => crate::close::usage(),
        Some("start") if flag => crate::start_usage(),
        Some("wait") if flag => crate::wait_usage(),
        Some("item") if flag => crate::item::usage_of(item_sub(&args[1..]), json),
        Some("item") => refuse(
            match item_sub(&args[1..]) {
                Sub::Check => "item check",
                Sub::New => "item new",
                Sub::Ready => "item ready",
            },
            json,
            arg,
        ),
        Some(
            command @ ("run" | "report" | "status" | "queue" | "pending" | "answer" | "close"
            | "start" | "wait"),
        ) => refuse(command, json, arg),
        _ => crate::usage(),
    })
}

/// Item 105 choice 12 and item 106 choice 17: the command `item`'s arguments name.
fn item_sub(args: &[OsString]) -> Sub {
    let bytes: Vec<&[u8]> = args.iter().map(|arg| arg.as_encoded_bytes()).collect();
    crate::item::sub(&bytes)
}

/// `run`'s flags whose value is a path: `--queue=` and `--notify=`.
fn run_path_flag(arg: &[u8]) -> bool {
    let name = arg.split(|&byte| byte == b'=').next().unwrap_or_default();
    arg.contains(&b'=') && (name == b"--queue" || name == b"--notify")
}

fn refuse(command: &str, json: bool, arg: &OsString) -> ExitCode {
    let shown = arg.to_string_lossy();
    let refusal = Refusal::new(
        "shipmaster",
        &format!("argument {shown} is not UTF-8"),
        WHY,
        NEXT,
    )
    .with_kind(RefusalCode::ArgumentNotUtf8)
    .with_arg(refusal_arg::ARGUMENT, &shown);
    crate::refuse(command, json, &refusal)
}
