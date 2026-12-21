#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const FILE: &str = "docs/items/item-901-w.md";
const KEYS: [&str; 18] = [
    "blocked_by",
    "can_mark_ready",
    "file",
    "item",
    "item_file_error",
    "lane",
    "main",
    "notes",
    "project",
    "ready",
    "record",
    "requirements",
    "schema",
    "source",
    "state",
    "text",
    "title",
    "version",
];
const NO_GIT: &str = "git is not installed or not on PATH";
struct F {
    c: Case,
    anchor: String,
}
impl F {
    fn new(name: &str) -> Self {
        let c = Case::new(&format!("104-{name}"));
        c.init();
        c.write("code.rs", "base\n");
        c.git(&["add", "."]);
        c.git(&["commit", "-m", "code"]);
        let anchor = c.git(&["rev-parse", "HEAD"]);
        for name in ["git", "shipcraft", "gh", "codex", "claude"] {
            let body = if name == "git" {
                format!("exec {} \"$@\"", quote(&c.git_program))
            } else {
                format!(
                    "printf '%s\\n' '{name}' >> {}\nexit 97",
                    quote(&c.root.join("ran"))
                )
            };
            let p = c.root.join("bin").join(name);
            fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::create_dir(c.root.join("tmp")).unwrap();
        let f = Self { c, anchor };
        f.card("901", &f.anchor);
        f.commit("card");
        f
    }
    fn card(&self, id: &str, anchor: &str) {
        self.c.write(&format!("docs/items/item-{id}-w.md"), &format!("# Item {id}: A person reads the card\n\nLane: behavior\nArea: a{id}\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: {anchor}\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n"));
    }
    fn commit(&self, message: &str) {
        self.c.git(&["add", "."]);
        self.c.git(&["commit", "-m", message]);
    }
    fn command(&self, id: &str, json_mode: bool) -> Command {
        let mut cmd = self.c.clean_command(Path::new(BIN), &self.c.home);
        cmd.env("PATH", self.c.root.join("bin"))
            .env("TMPDIR", self.c.root.join("tmp"))
            .args(["item", "check"])
            .arg(&self.c.project)
            .arg(id);
        if json_mode {
            cmd.arg("--json");
        }
        cmd
    }
    fn output(&self, id: &str, json_mode: bool) -> String {
        let out = output(self.command(id, json_mode));
        assert!(!self.c.root.join("ran").exists(), "an external tool ran");
        out
    }
    fn json(&self, id: &str) -> Value {
        serde_json::from_str(&self.output(id, true)).unwrap()
    }
    fn journal(&self, rows: &[Value]) {
        self.c.write(
            ".git/orq/journal.jsonl",
            &rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
        );
    }
    fn worktree(&self, id: &str) -> PathBuf {
        let p = self
            .c
            .root
            .join(format!("project with spaces.orq/item-{id}"));
        self.c.git(&[
            "worktree",
            "add",
            "-b",
            &format!("item/{id}-w"),
            p.to_str().unwrap(),
        ]);
        p
    }
    fn lock(&self, worktree: &Path, id: &str) -> (fs::File, PathBuf) {
        let dir = self
            .c
            .git_ok(worktree, &["rev-parse", "--absolute-git-dir"]);
        let p = Path::new(&dir).join("orq/run.lock");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(
            &p,
            format!("{{\"pid\":1,\"item\":\"{id}\",\"since\":\"2026-12-10T10:00:00.000Z\"}}\n"),
        )
        .unwrap();
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&p)
            .unwrap();
        file.try_lock().unwrap();
        (file, p)
    }
}
fn output(mut cmd: Command) -> String {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    text(&out.stdout).to_owned()
}
fn block(code: &str, text: impl Into<String>) -> Value {
    json!({"code":code,"text":text.into()})
}
fn mark(v: &Value, state: &str, blocks: Vec<Value>) {
    assert_eq!(v["state"], state);
    assert_eq!(v["can_mark_ready"], blocks.is_empty());
    assert_eq!(v["blocked_by"], json!(blocks));
}
fn started(f: &F, fact: impl AsRef<str>) {
    mark(
        &f.json("901"),
        "started",
        vec![block(
            "item_started",
            format!("item 901 has started: {}", fact.as_ref()),
        )],
    );
}
fn last(id: &str, ready: bool) -> String {
    format!(
        "{} item check: item {id} has every part of the ready card in docs/items/item-{id}-w.md, {}",
        me!(),
        if ready {
            "and it can be marked ready"
        } else {
            "but it cannot be marked ready"
        }
    )
}
fn note(anchor: &str, n: u32) -> Value {
    block(
        "anchor_behind",
        format!(
            "main has {n} {} after the anchor {anchor} that change files outside docs/; run the pre-RED gate again if they touch this item",
            if n == 1 { "commit" } else { "commits" }
        ),
    )
}
fn start(id: &str) -> Value {
    json!({"v":1,"kind":"start","item":id,"phase":"red","attempt":1,"agent":"codex","model":"gpt-6.1-sol","effort":"medium","at":"2026-12-10T10:00:00.000Z","pack":"none","red_commit":null,"lock":null})
}
fn end(id: &str) -> Value {
    json!({"v":1,"kind":"end","item":id,"phase":"red","attempt":1,"at":"2026-12-10T10:01:00.000Z","result":"refused","exit":1,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null})
}
fn merged(id: &str) -> Value {
    json!({"v":1,"kind":"merged","item":id,"at":"2026-12-10T11:00:00.000Z","pr":7,"head":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","merge_commit":"cccccccccccccccccccccccccccccccccccccccc","branch":format!("item/{id}-w"),"lock":null})
}
fn closed(id: &str) -> Value {
    json!({"v":1,"kind":"closed","item":id,"at":"2026-12-16T12:00:00.000Z","by":"migration","evidence":{"source":"pr","ref":"21"}})
}
#[test]
fn a_ready_card_on_main_can_be_marked_ready() {
    let f = F::new("ready");
    let v = f.json("901");
    mark(&v, "ready", vec![]);
    assert_eq!(
        v.as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        KEYS
    );
    assert_eq!(v["notes"], json!([]));
    assert_eq!(v["main"], json!({"base":"main","file":"same","error":null}));
    assert_eq!(v["record"]["anchor_on_main"], true);
    assert_eq!(v["record"]["anchor_behind"], 0);
    assert_eq!(v["text"], last("901", true));
    assert_eq!(f.output("901", false), format!("{}\n", last("901", true)));
}
#[test]
fn a_card_that_is_not_on_main_or_differs_there_is_uncommitted() {
    let f = F::new("uncommitted");
    f.card("902", &f.anchor);
    let path = "docs/items/item-902-w.md";
    let missing = block(
        "not_on_main",
        format!(
            "{path} is not on main; pull main first, and if it is still not there, land it by a PR, then check again"
        ),
    );
    for step in 0..3 {
        if step == 1 {
            f.c.git(&["add", path]);
        }
        if step == 2 {
            f.c.git(&["switch", "-c", "topic"]);
            f.commit("topic card");
        }
        let v = f.json("902");
        mark(&v, "uncommitted", vec![missing.clone()]);
        assert_eq!(v["main"]["file"], "missing");
    }
    f.c.git(&["switch", "main"]);
    let mut s = fs::read_to_string(f.c.project.join(FILE)).unwrap();
    s.push('\n');
    f.c.write(FILE, &s);
    let v = f.json("901");
    mark(
        &v,
        "uncommitted",
        vec![block(
            "differs_from_main",
            format!(
                "{FILE} differs from the file on main; pull main first, then land this file by a PR or take the file from main, and check again"
            ),
        )],
    );
    assert_eq!(v["main"]["file"], "differs");
    f.commit("changed card");
    mark(&f.json("901"), "ready", vec![]);
    fs::write(f.c.project.join(FILE), [0xff, 0xfe]).unwrap();
    f.commit("unread card");
    let v = f.json("901");
    mark(
        &v,
        "missing",
        vec![block("not_ready", "the card has 1 gap")],
    );
    assert_eq!(v["main"], json!({"base":"main","file":null,"error":null}));
    assert!(v["record"]["anchor_on_main"].is_null());
    assert!(v["record"]["anchor_behind"].is_null());
}
#[test]
fn an_anchor_that_main_does_not_contain_blocks_the_mark() {
    let f = F::new("anchor");
    f.c.git(&["switch", "-c", "side"]);
    f.c.write("side.rs", "side");
    f.commit("side");
    let side = f.c.git(&["rev-parse", "HEAD"]);
    f.c.git(&["switch", "main"]);
    for anchor in [side.as_str(), "deadbee"] {
        f.card("901", anchor);
        f.commit("anchor");
        let v = f.json("901");
        mark(
            &v,
            "blocked",
            vec![block(
                "anchor_not_on_main",
                format!(
                    "the anchor {anchor} is not a commit on main; pull main first, and if it is still not there, run the pre-RED gate again from main"
                ),
            )],
        );
        assert_eq!(v["record"]["anchor_on_main"], false);
        assert!(v["record"]["anchor_behind"].is_null());
    }
    let s = fs::read_to_string(f.c.project.join(FILE))
        .unwrap()
        .replace("- Anchor: deadbee\n", "");
    f.c.write(FILE, &s);
    f.commit("no anchor");
    let v = f.json("901");
    mark(
        &v,
        "missing",
        vec![block("not_ready", "the card has 1 gap")],
    );
    assert!(v["record"]["anchor_on_main"].is_null());
    assert!(v["record"]["anchor_behind"].is_null());
}
#[test]
fn commits_on_main_after_the_anchor_outside_docs_are_a_note() {
    let f = F::new("behind");
    f.c.write("code.rs", "change");
    f.commit("code");
    f.c.write("docs/note.md", "docs");
    f.commit("docs");
    let v = f.json("901");
    mark(&v, "ready", vec![]);
    assert_eq!(v["notes"], json!([note(&f.anchor, 1)]));
    assert_eq!(v["record"]["anchor_behind"], 1);
    assert_eq!(
        f.output("901", false),
        format!(
            "note: anchor_behind: {}\n{}\n",
            note(&f.anchor, 1)["text"].as_str().unwrap(),
            last("901", true)
        )
    );
    f.c.write("code.rs", "more");
    f.c.write("docs/note.md", "more");
    f.commit("mixed");
    let v = f.json("901");
    mark(&v, "ready", vec![]);
    assert_eq!(v["notes"], json!([note(&f.anchor, 2)]));
    assert_eq!(v["record"]["anchor_behind"], 2);
}
#[test]
fn a_started_item_cannot_be_marked_ready() {
    let f = F::new("started");
    f.journal(&[start("901"), end("901")]);
    started(&f, "the journal has its attempts");
    f.journal(&[]);
    mark(&f.json("901"), "ready", vec![]);
    let mut draft_start = start("901");
    draft_start["phase"] = json!("draft");
    f.journal(&[draft_start]);
    mark(&f.json("901"), "ready", vec![]);
    f.journal(&[]);
    f.c.git(&["branch", "item/901-w"]);
    started(&f, "branch item/901-w exists");
    f.c.git(&["switch", "item/901-w"]);
    started(&f, "its branch is checked out");
    f.c.git(&["switch", "main"]);
    f.c.git(&["branch", "-D", "item/901-w"]);
    let wt = f.worktree("901");
    let fact = format!("git lists its worktree {}", wt.display());
    started(&f, &fact);
    let (held, p) = f.lock(&wt, "901");
    started(&f, "a shipmaster run holds it");
    drop(held);
    fs::remove_file(&p).unwrap();
    fs::create_dir(&p).unwrap();
    started(&f, "its run lock cannot be read");
    fs::remove_dir(p).unwrap();
    fs::remove_dir_all(&wt).unwrap();
    started(&f, &fact);
    f.c.write(
        FILE,
        "# Item 901: A person reads the card\nLane: behavior\nArea: a901\n",
    );
    f.journal(&[start("901")]);
    let v = f.json("901");
    assert_eq!(v["state"], "started");
    assert_eq!(v["blocked_by"][0]["code"], "item_started");
    assert_eq!(v["blocked_by"][1]["code"], "not_ready");
}
#[test]
fn a_delivered_or_closed_item_is_done_and_cannot_be_marked_ready() {
    let f = F::new("finished");
    for (row, fact) in [(merged("901"), "merge"), (closed("901"), "closing")] {
        f.journal(&[row]);
        mark(
            &f.json("901"),
            "started",
            vec![block(
                "item_finished",
                format!("item 901 is done: the journal has its {fact}"),
            )],
        );
    }
    f.journal(&[merged("901"), start("901"), end("901")]);
    started(&f, "the journal has its attempts");
    f.worktree("901");
    f.journal(&[merged("901")]);
    mark(
        &f.json("901"),
        "started",
        vec![block(
            "item_finished",
            "item 901 is done: the journal has its merge",
        )],
    );
}
#[test]
fn an_item_that_status_shows_as_started_or_done_cannot_be_marked() {
    let f = F::new("status");
    for id in ["902", "903", "904", "905", "906"] {
        f.card(id, &f.anchor);
    }
    f.commit("six cards");
    f.c.write(".shipcraft.toml", include_str!("fixtures/shipcraft.toml"));
    f.journal(&[merged("901"), start("902"), end("902"), closed("904")]);
    f.c.git(&["branch", "item/903-w"]);
    let wt = f.worktree("905");
    let (_held, _p) = f.lock(&wt, "905");
    let q = f.c.root.join("q.toml");
    fs::write(&q,format!("[limits]\nwip = 4\n[projects.p1]\npath = {}\n[queue]\nnow = [\"p1 901\",\"p1 902\",\"p1 903\",\"p1 904\",\"p1 905\",\"p1 906\"]\n",json!(f.c.project))).unwrap();
    let mut cmd = f.c.clean_command(Path::new(BIN), &f.c.home);
    cmd.env("PATH", f.c.root.join("bin"))
        .args(["status", q.to_str().unwrap(), "--json"]);
    let status: Value = serde_json::from_str(&output(cmd)).unwrap();
    assert_eq!(status["projects"][0]["problem"], Value::Null);
    assert_eq!(status["entries"].as_array().unwrap().len(), 6);
    assert!(!f.c.root.join("ran").exists());
    for (id, code) in [
        ("901", "item_finished"),
        ("902", "item_started"),
        ("903", "item_started"),
        ("904", "item_finished"),
        ("905", "item_started"),
        ("906", ""),
    ] {
        let v = f.json(id);
        assert!(v["can_mark_ready"].is_boolean(), "missing can_mark_ready");
        let entry = status["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["item"] == id)
            .unwrap();
        let begun =
            ["running", "done", "waits_for_person"].contains(&entry["state"].as_str().unwrap());
        assert_eq!(v["can_mark_ready"], !begun, "{id}: {entry}");
        if code.is_empty() {
            assert_eq!(v["blocked_by"], json!([]));
        } else {
            assert_eq!(v["blocked_by"][0]["code"], code);
        }
    }
}
#[test]
fn a_project_that_git_cannot_read_blocks_the_mark_with_the_reason() {
    let f = F::new("unread");
    f.c.git(&["branch", "-m", "other"]);
    let v = f.json("901");
    assert_eq!(v["state"], "blocked");
    assert_eq!(v["blocked_by"].as_array().unwrap().len(), 1);
    assert_eq!(v["blocked_by"][0]["code"], "main_unread");
    assert!(
        v["main"]["error"]
            .as_str()
            .unwrap()
            .starts_with("git ls-tree failed: exit 128: ")
    );
    assert!(v["main"]["file"].is_null());
    assert!(v["record"]["anchor_on_main"].is_null());
    fs::remove_dir_all(f.c.project.join(".git")).unwrap();
    let v = f.json("901");
    assert_eq!(v["state"], "blocked");
    let blocks = v["blocked_by"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["code"], "state_unknown");
    assert!(
        blocks[0]["text"]
            .as_str()
            .unwrap()
            .contains("git rev-parse failed: ")
    );
    assert_eq!(blocks[1]["code"], "main_unread");
    assert!(
        v["main"]["error"]
            .as_str()
            .unwrap()
            .starts_with("git ls-tree failed: exit 128: ")
    );
    fs::remove_file(f.c.root.join("bin/git")).unwrap();
    let v = f.json("901");
    let blocks = vec![
        block(
            "state_unknown",
            format!("shipmaster cannot tell whether item 901 has started: {NO_GIT}"),
        ),
        block("main_unread", format!("main cannot be read: {NO_GIT}")),
    ];
    mark(&v, "blocked", blocks.clone());
    assert_eq!(v["main"], json!({"base":"main","file":null,"error":NO_GIT}));
    let want = format!(
        "blocked: state_unknown: {}\nblocked: main_unread: {}\n{}\n",
        blocks[0]["text"].as_str().unwrap(),
        blocks[1]["text"].as_str().unwrap(),
        last("901", false)
    );
    assert_eq!(f.output("901", false), want);
}
#[test]
fn the_text_view_names_what_blocks_and_what_to_note() {
    let f = F::new("text");
    f.c.write("code.rs", "change");
    f.commit("code");
    let mut s = fs::read_to_string(f.c.project.join(FILE)).unwrap();
    s.push('\n');
    f.c.write(FILE, &s);
    let differs = format!(
        "{FILE} differs from the file on main; pull main first, then land this file by a PR or take the file from main, and check again"
    );
    let expected = format!(
        "blocked: differs_from_main: {differs}\nnote: anchor_behind: {}\n{}\n",
        note(&f.anchor, 1)["text"].as_str().unwrap(),
        last("901", false)
    );
    assert_eq!(f.output("901", false), expected);
    f.c.write(FILE, &s.replace("- Process: one commit.\n", ""));
    f.commit("draft");
    f.journal(&[start("901")]);
    assert_eq!(
        f.output("901", false),
        format!(
            "process (prep): no Process bullet with text under ## Discovery card\nblocked: item_started: item 901 has started: the journal has its attempts\nnote: anchor_behind: {}\n{} item check: item 901 is not ready: 1 gap in {FILE}\n",
            note(&f.anchor, 1)["text"].as_str().unwrap(),
            me!()
        )
    );
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    mode: u32,
    kind: u8,
    bytes: Vec<u8>,
    modified: std::time::SystemTime,
}
fn snapshot(root: &Path) -> std::collections::BTreeMap<PathBuf, Stamp> {
    fn walk(path: &Path, out: &mut std::collections::BTreeMap<PathBuf, Stamp>) {
        let m = fs::symlink_metadata(path).unwrap();
        let (kind, bytes) = if m.file_type().is_symlink() {
            (
                2,
                fs::read_link(path)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            )
        } else if m.is_dir() {
            (1, vec![])
        } else {
            (0, fs::read(path).unwrap())
        };
        out.insert(
            path.into(),
            Stamp {
                mode: m.permissions().mode(),
                kind,
                bytes,
                modified: m.modified().unwrap(),
            },
        );
        if m.is_dir() {
            for e in fs::read_dir(path).unwrap() {
                walk(&e.unwrap().path(), out);
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, &mut out);
    out
}

#[test]
fn it_reads_git_and_the_journal_inside_a_session_and_writes_nothing() {
    let f = F::new("readonly");
    for id in ["902", "903", "904"] {
        f.card(id, &f.anchor);
    }
    f.commit("cards");
    f.journal(&[merged("902"), start("903"), end("903")]);
    f.worktree("904");
    let warm =
        f.c.clean_command(&f.c.git_program, &f.c.project)
            .env("TMPDIR", f.c.root.join("tmp"))
            .arg("--version")
            .output()
            .unwrap();
    assert!(warm.status.success());
    let before = snapshot(&f.c.root);
    for (id, state) in [
        ("901", "ready"),
        ("902", "started"),
        ("903", "started"),
        ("904", "started"),
    ] {
        let v = f.json(id);
        assert_eq!(v["state"], state);
        for json_mode in [false, true] {
            let outside = f.output(id, json_mode);
            for var in ["ORQ_SESSION", "SHIPMASTER_SESSION"] {
                let mut cmd = f.command(id, json_mode);
                cmd.env(var, "1");
                assert_eq!(output(cmd), outside);
                assert_eq!(snapshot(&f.c.root), before);
            }
        }
    }
    assert!(!f.c.root.join("ran").exists());
}
