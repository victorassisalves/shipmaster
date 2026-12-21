#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{fs, path::Path};
use support::{Case, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const FULL: &str = "# Item 901: Read the card\nLane: behavior\nArea: cli\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n## Choices\n1. One reader.\n## Frozen interface\nfn run();\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n## Pre-RED gate\n- Anchor: 2dcf887\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n";
#[test]
fn every_status_item_carries_its_ready_card_and_source() {
    let c = Case::new("103-status");
    let q = c.root.join("q.toml");
    let p2 = c.root.join("ungated");
    for p in [&c.project, &p2] {
        c.init_at(p);
        c.write_at(p, "docs/items/item-901-full.md", FULL);
        c.write_at(p,"docs/items/item-902-draft.md","# Item 902: Edit words\nLane: mechanical\nArea: docs\n## Discovery card\n- Source: https://example.invalid/b/2\n");
        c.write_at(
            p,
            "docs/items/item-903-bad.md",
            "# Item 903: Bad lane\nLane: sideways\nArea: cli\n",
        );
        c.git_ok(p, &["add", "--all"]);
        c.git_ok(p, &["commit", "-m", "fixture"]);
    }
    fs::write(&q,format!("[projects.gated]\npath = {}\ncard_gate = true\n[projects.ungated]\npath = {}\n[queue]\nnow = [\"gated 901\", \"gated 902\", \"gated 903\", \"gated 904\", \"ungated 901\", \"ungated 902\", \"ungated 903\", \"ungated 904\"]\n",json!(c.project),json!(p2))).unwrap();
    let out = c
        .clean_command(Path::new(BIN), &c.home)
        .args(["status"])
        .arg(&q)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["projects"].as_array().unwrap().len(), 2);
    for project in v["projects"].as_array().unwrap() {
        let gated = project["name"] == "gated";
        assert_eq!(project["card_gate"], gated);
        let p = if gated { &c.project } else { &p2 };
        let items = project["items"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        // Inspect the added status keys first: RED must fail here, before item check.
        for item in items {
            assert!(item.get("ready").is_some(), "missing ready: {item}");
            assert!(item.get("source").is_some(), "missing source: {item}");
        }
        for item in items {
            let id = item["id"].as_str().unwrap();
            if id == "904" {
                assert_eq!(
                    item["ready"],
                    json!({"complete":false,"gaps":["unread"],"owners":["prep"],"text":"the item file cannot be read"})
                );
                assert_eq!(
                    item["card"],
                    json!({"complete":false,"criteria":0,"gaps":["unread"],"text":"the item file cannot be read"})
                );
                assert!(item["source"].is_null());
                continue;
            }
            let out = c
                .clean_command(Path::new(BIN), &c.home)
                .args(["item", "check"])
                .arg(p)
                .arg(id)
                .arg("--json")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            assert!(out.stderr.is_empty());
            let checked: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(item["ready"], checked["ready"]);
            assert_eq!(item["source"], checked["source"]);
            match id {
                "901" => {
                    assert_eq!(item["ready"]["complete"], true);
                    assert_eq!(
                        item["source"],
                        json!({"url":"https://example.invalid/b/1","label":"Board"})
                    );
                    assert_eq!(
                        item["card"],
                        json!({"complete":true,"criteria":2,"gaps":[],"text":""})
                    );
                }
                "902" => {
                    assert_eq!(item["ready"]["complete"], false);
                    assert_eq!(
                        item["source"],
                        json!({"url":"https://example.invalid/b/2","label":null})
                    );
                    assert_eq!(
                        item["card"]["gaps"],
                        json!(["problem", "signal", "criteria"])
                    );
                }
                "903" => {
                    assert_eq!(item["ready"]["gaps"], json!(["unread"]));
                    assert!(item["source"].is_null());
                    assert_eq!(item["card"]["gaps"], json!(["unread"]));
                }
                _ => panic!("unexpected item {id}"),
            }
        }
    }
}
