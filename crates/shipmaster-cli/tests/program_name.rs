//! Item 123: the command names itself, while the v1 JSON envelope stays compatible.
include!("fixtures/me.rs");
use serde_json::{Value, json};
use std::{path::Path, process::Command, process::Output};

const BIN: &str = env!("CARGO_BIN_EXE_shipmaster");
const VERSION: &str = include_str!("../../../version.txt");

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .env_remove("HOME")
        // ADR-018 decision 9: a scratch data folder, never the real one.
        .env(
            "SHIPMASTER_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("program-name-{}", std::process::id()))
                .join("shipmaster-home"),
        )
        .env_remove("XDG_DATA_HOME")
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .args(args)
        .output()
        .unwrap()
}

fn document(out: &Output, code: i32) -> Value {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    assert!(out.stdout.ends_with(b"\n"), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn the_only_binary_is_named_shipmaster() {
    let manifest = include_str!("../Cargo.toml");
    let bins: Vec<_> = manifest
        .split("[[bin]]")
        .skip(1)
        .map(|table| {
            table
                .lines()
                .take_while(|line| !line.starts_with('['))
                .find_map(|line| line.strip_prefix("name = "))
                .unwrap()
                .trim_matches('"')
        })
        .collect();
    assert_eq!(bins, ["shipmaster"]);
    assert_eq!(Path::new(BIN).file_stem().unwrap(), "shipmaster");
}

#[test]
fn version_prints_shipmaster_and_the_version_file() {
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    assert_eq!(
        out.stdout,
        format!("shipmaster {}\n", VERSION.trim()).as_bytes()
    );
}

#[test]
fn every_usage_line_names_shipmaster() {
    for (args, usage) in [
        (
            vec![],
            "run <project> <item> [--dry-run] | shipmaster --version",
        ),
        (
            vec!["bogus"],
            "run <project> <item> [--dry-run] | shipmaster --version",
        ),
        (
            vec!["run"],
            "run <project> <item> [--dry-run] | shipmaster --version",
        ),
        (vec!["status"], "status <file> [--json]"),
        (vec!["queue"], "queue <file> [--once]"),
        (vec!["pending"], "pending <file> [--json]"),
        (
            vec!["answer"],
            "answer <file> <id> <choice> [--note] [--json]",
        ),
        (vec!["report"], "report <project> [<item>] [--json]"),
        (
            vec!["watch"],
            "watch <file> <project> <id> [--json] [--after=<cursor>] [--limit=<n>] [--follow]",
        ),
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
        assert_eq!(
            out.stderr,
            format!("shipmaster: usage: shipmaster {usage}\n").as_bytes(),
            "{args:?}"
        );
    }
}

#[test]
fn refusals_say_shipmaster_and_the_error_document_keeps_by_orq() {
    let missing = std::env::temp_dir().join(format!("item123-missing-{}.toml", std::process::id()));
    assert!(!missing.exists());
    let file = missing.to_str().unwrap();
    let what = format!("queue file {file} cannot be read");
    let why = format!("{file} does not exist");
    let next = "give shipmaster the path of a queue file it can read";
    let lines = [
        format!("shipmaster refused: {what}"),
        format!("Why: {why}"),
        format!("Next: {next}"),
    ];
    let out = run(&["status", file]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(out.stderr, format!("{}\n", lines.join("\n")).as_bytes());
    let v = document(&run(&["status", file, "--json"]), 1);
    assert_eq!(v["schema"], concat!(json_name!(), "-error"));
    assert_eq!(v["version"], 1);
    assert_eq!(v["by"], json_name!());
    assert_eq!(v["code"], "queue_file_missing");
    assert_eq!(v["what"], what);
    assert_eq!(v["why"], why);
    assert_eq!(v["next"], next);
    assert_eq!(v["lines"], json!(lines));
    assert_eq!(v["text"], lines.join("\n"));
    let v = document(&run(&["status", "--json", "--bogus"]), 2);
    assert_eq!(v["schema"], concat!(json_name!(), "-error"));
    assert_eq!(v["version"], 1);
    assert_eq!(v["code"], "usage");
    assert_eq!(v["by"], json_name!());
    assert_eq!(v["what"], "shipmaster status <file> [--json]");
    assert_eq!(
        v["text"],
        "shipmaster: usage: shipmaster status <file> [--json]"
    );
}

#[test]
fn release_please_tags_shipmaster_and_continues_the_version() {
    let config: Value =
        serde_json::from_str(include_str!("../../../release-please-config.json")).unwrap();
    let package = &config["packages"]["."];
    assert_eq!(package["package-name"], "shipmaster");
    assert_eq!(package["release-type"], "simple");
    assert!(package.get("component").is_none());
    assert_eq!(package["initial-version"], "0.1.0");
    assert_eq!(package["bump-minor-pre-major"], true);
    let bootstrap = config["bootstrap-sha"].as_str().unwrap();
    assert_eq!(bootstrap.len(), 40);
    assert!(bootstrap.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let manifest: Value =
        serde_json::from_str(include_str!("../../../.release-please-manifest.json")).unwrap();
    assert_eq!(manifest, json!({".": VERSION.trim()}));
}
