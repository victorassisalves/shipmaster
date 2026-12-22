include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
#[allow(dead_code)]
#[path = "fixtures/write_set.rs"]
mod write_set;

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

// Each case collects mismatches so every row is exercised, even at RED.
fn check_rows(name: &str, rows: &[(&str, &[&[u8]])], refused: bool) {
    let c = support::Case::new(name);
    let mut failures = Vec::new();
    for &(sub, args) in rows {
        for append_json in [false, true] {
            let json_mode = append_json || args.contains(&b"--json".as_slice());
            let mut cmd = c.clean_command(
                Path::new(env!(concat!("CARGO_BIN_EXE_", me!()))),
                &c.project,
            );
            cmd.env("PATH", c.root.join("bin"));
            for arg in args {
                cmd.arg(OsStr::from_bytes(arg));
            }
            if append_json {
                cmd.arg("--json");
            }
            write_set::prepare(&mut cmd, &c.root);
            let snap = write_set::before(&cmd, &c.root, &[]);
            let out = cmd.output().unwrap();
            snap.after();

            let command = format!("item {sub}");
            let (code, status, arguments, what, why, next, text) = if refused {
                let shown = args
                    .iter()
                    .find(|arg| std::str::from_utf8(arg).is_err())
                    .map(|arg| String::from_utf8_lossy(arg).into_owned())
                    .expect("a refusal row has a non-UTF-8 argument");
                let what = format!("argument {shown} is not UTF-8");
                let why = format!(
                    "{} reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8",
                    me!()
                );
                let next = format!(
                    "give that argument in UTF-8 (rename the file or folder if its name is not), then run {} again",
                    me!()
                );
                let text = format!("{} refused: {what}\nWhy: {why}\nNext: {next}", me!());
                (
                    "argument_not_utf8",
                    1,
                    json!({"argument": shown}),
                    what,
                    why,
                    next,
                    text,
                )
            } else {
                let slots = if sub == "new" {
                    "<project> <id> <slug>"
                } else {
                    "<project> <id>"
                };
                let what = format!("{} {command} {slots} [--json]", me!());
                let text = format!("{}: usage: {what}", me!());
                (
                    "usage",
                    2,
                    json!({}),
                    what,
                    String::new(),
                    String::new(),
                    text,
                )
            };
            let matches = if json_mode {
                let expected = json!({
                    "schema": concat!(json_name!(), "-error"),
                    "version": 1,
                    "by": json_name!(),
                    "command": command,
                    "code": code,
                    "args": arguments,
                    "what": what,
                    "why": why,
                    "next": next,
                    "text": text,
                    "lines": text.lines().collect::<Vec<_>>()
                });
                out.status.code() == Some(status)
                    && out.stderr.is_empty()
                    && serde_json::from_slice::<Value>(&out.stdout).ok() == Some(expected)
            } else {
                out.status.code() == Some(status)
                    && out.stdout.is_empty()
                    && out.stderr == format!("{text}\n").as_bytes()
            };
            if !matches {
                failures.push(format!(
                    "{args:?}, append_json={append_json}: expected exit {status}, {code}, {command}, text={text:?}; got exit {:?}, stdout={:?}, stderr={:?}",
                    out.status.code(),
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_repro_of_e43_gets_the_item_usage_line() {
    check_rows(
        "item155-repro",
        &[
            ("check", &[b"item", b"bogus", b"x\xff"]),
            ("check", &[b"item", b"check", b"001", b"extra", b"x\xff"]),
        ],
        false,
    );
}

#[test]
fn a_subcommand_word_that_is_not_utf8_is_usage() {
    check_rows(
        "item155-subcommand",
        &[
            ("check", &[b"item", b"\xff"]),
            ("check", &[b"item", b"ch\xffeck", b"p", b"001"]),
            ("check", &[b"item", b"n\xffew", b"p", b"001", b"slug"]),
            ("check", &[b"item", b"--json", b"p\xff", b"001"]),
            ("check", &[b"item", b"\xff", b"p\xff", b"0\xff1"]),
        ],
        false,
    );
}

#[test]
fn a_word_after_a_subcommand_that_does_not_exist_is_usage() {
    check_rows(
        "item155-unknown",
        &[
            ("check", &[b"item", b"show", b"p\xff", b"001"]),
            ("check", &[b"item", b"show", b"p", b"0\xff1"]),
            ("check", &[b"item", b"Check", b"p\xff", b"001"]),
            ("check", &[b"item", b"news", b"p", b"001", b"s\xff"]),
            ("check", &[b"item", b"show", b"--json", b"p\xff"]),
        ],
        false,
    );
}

#[test]
fn a_word_past_the_last_slot_is_usage() {
    check_rows(
        "item155-extra",
        &[
            ("check", &[b"item", b"check", b"p", b"001", b"x\xff"]),
            ("check", &[b"item", b"check", b"p", b"001", b"a", b"x\xff"]),
            (
                "check",
                &[b"item", b"check", b"--json", b"p", b"001", b"x\xff"],
            ),
            ("new", &[b"item", b"new", b"p", b"001", b"slug", b"x\xff"]),
            (
                "new",
                &[b"item", b"--json", b"new", b"p", b"001", b"slug", b"x\xff"],
            ),
            (
                "new",
                &[b"item", b"new", b"p", b"001", b"slug", b"a", b"x\xff"],
            ),
            ("ready", &[b"item", b"ready", b"p", b"901", b"x\xff"]),
            (
                "ready",
                &[b"item", b"ready", b"--json", b"p", b"901", b"x\xff"],
            ),
        ],
        false,
    );
}

#[test]
fn a_value_the_subcommand_takes_is_still_refused() {
    check_rows(
        "item155-values",
        &[
            ("check", &[b"item", b"check", b"p\xff", b"001"]),
            ("check", &[b"item", b"check", b"p", b"0\xff1"]),
            ("check", &[b"item", b"check", b"p\xff"]),
            ("check", &[b"item", b"check", b"p\xff", b"001", b"x"]),
            ("check", &[b"item", b"--json", b"check", b"p\xff", b"001"]),
            ("check", &[b"item", b"check", b"p\xff", b"0\xff1"]),
            ("new", &[b"item", b"new", b"p\xff", b"001", b"s"]),
            ("new", &[b"item", b"new", b"p", b"0\xff1", b"s"]),
            ("new", &[b"item", b"new", b"p", b"001", b"s\xff"]),
            ("new", &[b"item", b"new", b"p\xff"]),
            (
                "new",
                &[b"item", b"new", b"--json", b"p", b"001", b"s\xff", b"x"],
            ),
            ("ready", &[b"item", b"ready", b"p\xff", b"901"]),
            ("ready", &[b"item", b"ready", b"p", b"9\xff01"]),
            ("ready", &[b"item", b"ready", b"p\xff"]),
        ],
        true,
    );
}

#[test]
fn a_flag_that_is_not_utf8_is_still_usage() {
    check_rows(
        "item155-flags",
        &[
            ("check", &[b"item", b"-\xff"]),
            ("check", &[b"item", b"check", b"p", b"001", b"-\xff"]),
            ("check", &[b"item", b"check", b"--js\xffon", b"p", b"001"]),
            ("check", &[b"item", b"show", b"-\xff"]),
            ("new", &[b"item", b"new", b"p", b"001", b"-\xff"]),
            ("new", &[b"item", b"--x\xff", b"new", b"p", b"001", b"s"]),
            ("ready", &[b"item", b"ready", b"p", b"901", b"-\xff"]),
        ],
        false,
    );
}
