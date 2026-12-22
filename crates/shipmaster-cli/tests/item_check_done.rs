#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use support::{Case, quote};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));

#[test]
fn a_done_item_has_no_anchor_behind_note_in_its_check() {
    let c = Case::new("154-done");
    c.init();
    c.write("code.rs", "base\n");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "code"]);
    let anchor = c.git(&["rev-parse", "HEAD"]);
    c.write("docs/items/item-901-w.md", &format!("# Item 901: A person reads the card\n\nLane: behavior\nArea: a901\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: {anchor}\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n"));

    c.git(&["add", "."]);
    c.git(&["commit", "-m", "card"]);
    c.write("code.rs", "changed\n");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "second code"]);
    for name in ["git", "shipcraft", "gh", "codex", "claude"] {
        let body = if name == "git" {
            format!("exec {} \"$@\"", quote(&c.git_program))
        } else {
            format!(
                "printf '%s\\n' '{name}' >> {}\nexit 97",
                quote(&c.root.join("ran"))
            )
        };
        let path = c.root.join("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let check = || -> Value {
        let output = c
            .clean_command(Path::new(BIN), &c.home)
            .env("PATH", c.root.join("bin"))
            .args(["item", "check"])
            .arg(&c.project)
            .args(["901", "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        assert!(!c.root.join("ran").exists(), "an external tool ran");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let before = check();
    assert_eq!(before["notes"][0]["code"], "anchor_behind");
    c.write(".git/orq/journal.jsonl", &format!("{}\n", json!({"v":1,"kind":"closed","item":"901","at":"2026-12-16T12:00:00.000Z","by":"migration","evidence":{"source":"pr","ref":"21"}})));
    let done = check();
    assert_eq!(done["notes"], json!([]));
    assert_eq!(done["record"]["anchor_on_main"], true);
    assert_eq!(done["record"]["anchor_behind"], 1);
    assert_eq!(done["blocked_by"][0]["code"], "item_finished");
}
