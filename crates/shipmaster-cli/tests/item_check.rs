#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{Command, Output},
};
use support::{Case, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const USAGE: &str = concat!(
    me!(),
    ": usage: ",
    me!(),
    " item check <project> <id> [--json]\n"
);
const FULL: &str = "# Item 901: A person reads the card\n\nLane: behavior\nArea: cli\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: 2dcf887\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n";
const DRAFT: &str = "# Item 902: A person sees every part of the card that is still missing today\n\nLane: behavior\nArea: cli, json\n\n## Discovery card\n\n- Problem: a card can miss parts.\n- Success signal: one command lists them.\n- Source: https://example.invalid/b/2\n\n## Frozen interface\n\n<fill: the command>\n\n## Acceptance criteria\n\n1. It lists the gaps.\n2. <fill: a criterion>\n2. It exits 0.\n";
fn fixture(name: &str) -> Case {
    let c = Case::new(&format!("103-{name}"));
    for (name, content) in [
        ("901-full", FULL),
        ("902-draft", DRAFT),
        (
            "903-bad",
            "# Item 903: Bad lane\nLane: sideways\nArea: cli\n",
        ),
        (
            "904-mechanical",
            "# Item 904: Edit the wording\nLane: mechanical\nArea: docs\n## Discovery card\n- Problem: wording.\n- Success signal: clear.\n- Process: one commit.\n## Acceptance criteria\n1. Clear.\n## Pre-RED gate\n- Anchor: 2dcf887\n- Result: passed\n- Product lines: 0\n",
        ),
        (
            "905-prefix",
            "# A card with no prefix\nArea: cli\n## Acceptance criteria\n1. A criterion.\n",
        ),
    ] {
        c.write(&format!("docs/items/item-{name}.md"), content);
    }
    c
}
fn command(c: &Case) -> Command {
    let mut cmd = c.clean_command(Path::new(BIN), &c.home);
    // No external tool is needed. A call to one makes the output assertion fail.
    cmd.env("PATH", c.root.join("bin"));
    cmd
}
fn run(c: &Case, args: &[&str]) -> Output {
    command(c).args(args).output().unwrap()
}
fn check(c: &Case, id: &str, json: bool) -> Output {
    let mut cmd = command(c);
    cmd.args(["item", "check"]).arg(&c.project).arg(id);
    if json {
        cmd.arg("--json");
    }
    cmd.output().unwrap()
}
fn success(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn document(c: &Case, id: &str) -> Value {
    let out = check(c, id, true);
    success(&out);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn requirement<'a>(v: &'a Value, code: &str) -> &'a Value {
    v["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == code)
        .unwrap()
}
fn golden() -> Value {
    serde_json::from_str(include_str!("fixtures/json-v1/shipmaster-item-check.json")).unwrap()
}
fn codes() -> Vec<String> {
    golden()["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap().into())
        .collect()
}
fn assert_parts(v: &Value) {
    let rows = v["requirements"].as_array().unwrap();
    assert_eq!(rows.len(), 23);
    assert_eq!(
        rows.iter()
            .map(|r| r["code"].as_str().unwrap())
            .collect::<Vec<_>>(),
        codes()
    );
    let missing: Vec<_> = rows
        .iter()
        .filter(|r| r["met"] == false)
        .map(|r| r["code"].clone())
        .collect();
    assert_eq!(v["ready"]["gaps"], json!(missing));
    for r in rows {
        assert_eq!(
            r.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["applies", "code", "field", "gap", "met", "owner"]
        );
        assert_eq!(r["gap"].is_string(), r["met"] == false);
    }
}
#[test]
fn the_json_document_matches_its_golden_file() {
    let c = fixture("golden");
    let out = check(&c, "902", true);
    success(&out);
    let got = text(&out.stdout).replace(c.root.to_str().unwrap(), "<root>");
    let expected = include_str!("fixtures/json-v1/shipmaster-item-check.json");
    if got != expected {
        let seen = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(concat!(json_name!(), "-item-check.seen.json"));
        fs::write(&seen, &got).unwrap();
        panic!("item-check v1 changed; output in {}", seen.display());
    }
}
#[test]
fn a_complete_card_has_no_gap_and_every_part_is_met() {
    let c = fixture("full");
    let v = document(&c, "901");
    assert_parts(&v);
    assert_eq!(
        v.as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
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
            "version"
        ]
    );
    assert_eq!(v["schema"], concat!(json_name!(), "-item-check"));
    assert_eq!(v["version"], 1);
    assert_eq!(v["project"], json!(c.project));
    assert_eq!(v["item"], "901");
    assert_eq!(v["file"], "docs/items/item-901-full.md");
    assert!(v["item_file_error"].is_null());
    assert_eq!(v["title"], "A person reads the card");
    assert_eq!(v["lane"], "behavior");
    assert_eq!(
        v["source"],
        json!({"url":"https://example.invalid/b/1", "label":"Board"})
    );
    assert_eq!(
        v["ready"],
        json!({"complete":true,"gaps":[],"owners":[],"text":""})
    );
    assert_eq!(
        v["record"],
        json!({"anchor":"2dcf887", "anchor_on_main":null,"anchor_behind":null, "result":"passed", "cases":12,"product_lines":400,"adversarial":"a317792","weighted_hundredths":54400,"case_limit":24,"line_limit":1000,"overrun_percent":136})
    );
    for r in v["requirements"].as_array().unwrap() {
        assert_eq!(r["met"], true);
        assert_eq!(r["applies"], true);
        let expected = requirement(&golden(), r["code"].as_str().unwrap()).clone();
        assert_eq!(r["owner"], expected["owner"]);
        assert_eq!(r["field"], expected["field"]);
    }
    let line = format!(
        "{} item check: item 901 has every part of the ready card in docs/items/item-901-full.md, but it cannot be marked ready",
        me!()
    );
    assert_eq!(v["text"], line);
    assert_eq!(v["state"], "blocked");
    assert_eq!(v["can_mark_ready"], false);
    assert_eq!(v["notes"], json!([]));
    assert_eq!(
        v["main"],
        json!({"base":"main","file":null,"error":"git is not installed or not on PATH"})
    );
    let blocks = json!([
        {"code":"state_unknown","text":"shipmaster cannot tell whether item 901 has started: git is not installed or not on PATH"},
        {"code":"main_unread","text":"main cannot be read: git is not installed or not on PATH"}
    ]);
    assert_eq!(v["blocked_by"], blocks);
    let out = check(&c, "901", false);
    success(&out);
    let mut expected = String::new();
    for block in blocks.as_array().unwrap() {
        expected += &format!(
            "blocked: {}: {}\n",
            block["code"].as_str().unwrap(),
            block["text"].as_str().unwrap()
        );
    }
    expected += &format!("{line}\n");
    assert_eq!(text(&out.stdout), expected);
}
#[test]
fn a_mechanical_card_skips_the_parts_of_the_behavior_lane() {
    let c = fixture("mechanical");
    let v = document(&c, "904");
    assert_parts(&v);
    assert_eq!(v["lane"], "mechanical");
    assert_eq!(v["ready"]["complete"], true);
    assert!(v["record"]["cases"].is_null());
    assert_eq!(v["record"]["weighted_hundredths"], 0);
    for r in v["requirements"].as_array().unwrap() {
        let applies = ![
            "choices",
            "frozen_interface",
            "gate_cases",
            "cases_over",
            "adversarial",
        ]
        .contains(&r["code"].as_str().unwrap());
        assert_eq!(r["applies"], applies);
        assert_eq!(r["met"], if applies { json!(true) } else { Value::Null });
    }
}
#[test]
fn a_part_that_was_not_judged_is_neither_met_nor_missing() {
    let c = fixture("not-judged");
    let v = document(&c, "905");
    assert_parts(&v);
    assert_eq!(v["title"], "A card with no prefix");
    assert!(v["lane"].is_null());
    assert_eq!(
        v["ready"]["gaps"],
        json!([
            "title_missing",
            "lane",
            "section",
            "process",
            "choices",
            "frozen_interface",
            "gate",
            "gate_anchor",
            "gate_result",
            "gate_lines",
            "gate_cases",
            "adversarial"
        ])
    );
    assert_eq!(v["ready"]["owners"], json!(["owner", "prep"]));
    for r in v["requirements"].as_array().unwrap() {
        assert_eq!(r["applies"], true);
        let unjudged = [
            "title_too_long",
            "title_is_id",
            "problem",
            "signal",
            "lines_over",
            "cases_over",
        ]
        .contains(&r["code"].as_str().unwrap());
        assert_eq!(r["met"].is_null(), unjudged, "{r}");
    }
}
#[test]
fn an_unread_file_has_the_one_gap_unread_and_why() {
    let c = fixture("unread");
    fs::write(
        c.project.join("docs/items/item-906-bytes.md"),
        b"# Item 906: \xff\n",
    )
    .unwrap();
    for (id, file, detail) in [
        (
            "903",
            "bad",
            "lane `sideways` is neither behavior nor mechanical",
        ),
        ("906", "bytes", "stream did not contain valid UTF-8"),
    ] {
        let v = document(&c, id);
        assert_parts(&v);
        for key in ["title", "lane", "source"] {
            assert!(v[key].is_null(), "{v}");
        }
        assert_eq!(v["file"], format!("docs/items/item-{id}-{file}.md"));
        let why = v["item_file_error"].as_str().unwrap();
        assert!(
            why.starts_with(&format!("docs/items/item-{id}-{file}.md: ")),
            "{why}"
        );
        assert!(why.contains(detail), "{why}");
        assert_eq!(
            v["ready"],
            json!({"complete":false,"gaps":["unread"],"owners":["prep"],"text":"the item file cannot be read"})
        );
        for r in v["requirements"].as_array().unwrap() {
            assert_eq!(r["applies"], true);
            assert_eq!(
                r["met"],
                if r["code"] == "unread" {
                    json!(false)
                } else {
                    Value::Null
                }
            );
        }
    }
}
#[test]
fn the_text_view_lists_each_gap_with_its_owner_then_one_line() {
    let c = fixture("text");
    let g = golden();
    let mut expected = String::new();
    for r in g["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["met"] == false)
    {
        expected += &format!(
            "{} ({}): {}\n",
            r["code"].as_str().unwrap(),
            r["owner"].as_str().unwrap(),
            r["gap"].as_str().unwrap()
        );
    }
    for block in g["blocked_by"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["code"] != "not_ready")
    {
        expected += &format!(
            "blocked: {}: {}\n",
            block["code"].as_str().unwrap(),
            block["text"].as_str().unwrap()
        );
    }
    expected += &format!("{}\n", g["text"].as_str().unwrap());
    let out = check(&c, "902", false);
    success(&out);
    assert_eq!(text(&out.stdout), expected);
    let expected = concat!(
        "unread (prep): the item file cannot be read: docs/items/item-903-bad.md: lane `sideways` is neither behavior nor mechanical\n",
        "blocked: state_unknown: shipmaster cannot tell whether item 903 has started: git is not installed or not on PATH\n",
        me!(),
        " item check: item 903 is not ready: 1 gap in docs/items/item-903-bad.md\n"
    );
    let out = check(&c, "903", false);
    success(&out);
    assert_eq!(text(&out.stdout), expected);
}
fn refusal(
    out: Output,
    code: &str,
    args: Value,
    what: &str,
    why: &str,
    next: &str,
    json_mode: bool,
) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let message = format!("{} refused: {what}\nWhy: {why}\nNext: {next}", me!());
    if json_mode {
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"args":args,"by":json_name!(),"code":code,"command":"item check","lines":message.lines().collect::<Vec<_>>(),"next":next,"schema":concat!(json_name!(),"-error"),"text":message,"version":1,"what":what,"why":why})
        );
    } else {
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), format!("{message}\n"));
    }
}
#[test]
fn a_project_that_is_not_a_folder_or_an_item_without_one_file_is_refused() {
    let c = fixture("refusals");
    let absent = c.root.join("absent");
    let plain = c.root.join("file");
    fs::write(&plain, "x").unwrap();
    let empty = c.root.join("empty");
    fs::create_dir(&empty).unwrap();
    c.write("docs/items/item-907-z.md", "# Item 907: z\n");
    c.write("docs/items/item-907-a.md", "# Item 907: a\n");
    for (path, id, kind) in [
        (absent.to_str().unwrap(), "901", 0),
        (plain.to_str().unwrap(), "901", 0),
        (c.project.to_str().unwrap(), "90", 1),
        ("../project with spaces", "90", 1),
        (empty.to_str().unwrap(), "901", 1),
        (c.project.to_str().unwrap(), "907", 2),
    ] {
        let files = "docs/items/item-907-a.md, docs/items/item-907-z.md";
        let (code, args, what, why, next) = match kind {
            0 => (
                "project_not_found",
                json!({"path":path}),
                format!("project {path} is not a folder"),
                format!(
                    "{} item check reads the item file in the project's folder",
                    me!()
                ),
                format!(
                    "give the path of the project's folder, as for {} run",
                    me!()
                ),
            ),
            1 => (
                "item_file_missing",
                json!({"path":path,"item":id}),
                format!("item {id} has no item file in {path}"),
                format!(
                    "{} item check reads docs/items/item-{id}-*.md in the project's folder, and there is none",
                    me!()
                ),
                "write that file, or give the id of an item that has one".into(),
            ),
            _ => (
                "item_file_ambiguous",
                json!({"path":path,"item":id,"files":files}),
                format!("item {id} has more than one item file in {path}: {files}"),
                "an id must name one file in docs/items".into(),
                format!("keep one file docs/items/item-{id}-*.md and rename or remove the others"),
            ),
        };
        for json_mode in [false, true] {
            let mut argv = vec!["item", "check", path, id];
            if json_mode {
                argv.push("--json");
            }
            refusal(
                run(&c, &argv),
                code,
                args.clone(),
                &what,
                &why,
                &next,
                json_mode,
            );
        }
    }
    for json_mode in [false, true] {
        let mut cmd = command(&c);
        cmd.args(["item", "check"])
            .arg(std::ffi::OsStr::from_bytes(b"proj\xff"))
            .arg("901");
        if json_mode {
            cmd.arg("--json");
        }
        refusal(
            cmd.output().unwrap(),
            "argument_not_utf8",
            json!({"argument":"proj�"}),
            "argument proj� is not UTF-8",
            &format!(
                "{} reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8",
                me!()
            ),
            &format!(
                "give that argument in UTF-8 (rename the file or folder if its name is not), then run {} again",
                me!()
            ),
            json_mode,
        );
    }
}
fn usage(out: Output, json_mode: bool) {
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    if json_mode {
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["schema"], concat!(json_name!(), "-error"));
        assert_eq!(v["version"], 1);
        assert_eq!(v["command"], "item check");
        assert_eq!(v["code"], "usage");
        assert_eq!(v["text"], USAGE.trim_end());
    } else {
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), USAGE);
    }
}
#[test]
fn a_call_in_another_form_gets_the_usage_line() {
    let c = fixture("usage");
    let p = c.project.to_str().unwrap();
    for args in [
        vec!["item"],
        vec!["item", "check"],
        vec!["item", "check", p],
        vec!["item", "check", p, "901", "902"],
        vec!["item", "check", p, "9-01"],
        vec!["item", "check", p, "Item901"],
        vec!["item", "check", p, "docs/items/item-901-full.md"],
        vec!["item", "check", p, "901", "--bogus"],
        vec!["item", "check", p, "901", "--json=1"],
        vec!["item", "show", p, "901"],
    ] {
        usage(run(&c, &args), false);
        let mut args = args;
        args.push("--json");
        usage(run(&c, &args), true);
    }
    for json_mode in [false, true] {
        let mut cmd = command(&c);
        cmd.args(["item", "check", p, "901"])
            .arg(std::ffi::OsStr::from_bytes(b"-\xff"));
        if json_mode {
            cmd.arg("--json");
        }
        usage(cmd.output().unwrap(), json_mode);
    }
    for args in [
        vec!["item", "--json", "check", p, "901"],
        vec!["item", "check", "--json", p, "901", "--json"],
    ] {
        let out = run(&c, &args);
        success(&out);
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            document(&c, "901")
        );
    }
}
#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    mode: u32,
    kind: u8,
    bytes: Vec<u8>,
    modified: std::time::SystemTime,
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Stamp> {
    fn walk(path: &Path, out: &mut BTreeMap<PathBuf, Stamp>) {
        let m = fs::symlink_metadata(path).unwrap();
        let (kind, bytes) = if m.file_type().is_symlink() {
            (
                2,
                fs::read_link(path).unwrap().as_os_str().as_bytes().to_vec(),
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
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}
#[test]
fn it_reads_inside_an_agent_session_and_writes_nothing() {
    let c = fixture("session");
    let before = snapshot(&c.root);
    for (id, json_mode, exit) in [
        ("902", false, 0),
        ("902", true, 0),
        ("903", false, 0),
        ("903", true, 0),
        ("90", false, 1),
        ("90", true, 1),
    ] {
        let outside = check(&c, id, json_mode);
        assert_eq!(outside.status.code(), Some(exit), "{outside:?}");
        for var in ["ORQ_SESSION", "SHIPMASTER_SESSION"] {
            let mut cmd = command(&c);
            cmd.args(["item", "check"])
                .arg(&c.project)
                .arg(id)
                .env(var, "1");
            if json_mode {
                cmd.arg("--json");
            }
            let inside = cmd.output().unwrap();
            assert_eq!(inside.status.code(), outside.status.code());
            assert_eq!(inside.stdout, outside.stdout);
            assert_eq!(inside.stderr, outside.stderr);
        }
    }
    assert_eq!(snapshot(&c.root), before);
}
#[test]
fn the_project_is_a_path_and_needs_no_queue_file() {
    let c = fixture("relative");
    symlink(&c.project, c.home.join("link")).unwrap();
    for p in [
        "../project with spaces",
        "./../project with spaces/../project with spaces/",
        "link",
    ] {
        let out = run(&c, &["item", "check", p, "901", "--json"]);
        success(&out);
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["project"], json!(c.project));
        assert_eq!(v["ready"]["complete"], true);
    }
    assert!(!c.project.join(".git").exists());
    assert!(!c.home.join(".shipmaster").exists());
    assert_eq!(fs::read_dir(&c.home).unwrap().count(), 1);
}
