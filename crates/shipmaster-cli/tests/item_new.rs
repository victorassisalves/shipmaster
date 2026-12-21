#![cfg(unix)]
//! Item 105: a person starts a card through the public command line.
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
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
    " item new <project> <id> <slug> [--json]\n"
);
const SLUG: &str = "a-person-starts-a-card";
const TITLE: &str = "A person starts a card";
const FIRST_MARKER: &str =
    "<fill: a Lane: line, behavior or mechanical, and an Area: line with the areas it touches>";
fn template(id: &str, title: &str) -> String {
    format!(
        "# Item {id}: {title}\n\n\
<fill: a Lane: line, behavior or mechanical, and an Area: line with the areas it touches>\n\n\
<fill: what changes, in a few bullets; what must come before this item>\n\n\
## Discovery card\n\n\
- Problem:\n\
- Success signal:\n\
- Out of this item:\n\
- Process:\n\n\
## Choices\n\n\
## Behavior\n\n\
<fill: what the program does, with its exact texts and exit codes>\n\n\
## Frozen interface\n\n\
## Acceptance criteria (countable)\n\n\
## Limits and open points for later items (not tested here)\n\n\
<fill: what this item leaves out, and why>\n\n\
## Pre-RED gate\n\n\
- Anchor:\n\
- Result:\n\
- Cases:\n\
- Product lines:\n\
- Adversarial check:\n\n\
## Expected size\n\n\
<fill: the cases, and the product lines measured against main>\n"
    )
}
fn command(c: &Case) -> Command {
    let mut cmd = c.clean_command(Path::new(BIN), &c.home);
    cmd.env("PATH", c.root.join("bin"));
    cmd
}
fn new_command(c: &Case, project: &Path, id: &str, slug: &str, json_mode: bool) -> Command {
    let mut cmd = command(c);
    cmd.args(["item", "new"]).arg(project).args([id, slug]);
    if json_mode {
        cmd.arg("--json");
    }
    cmd
}
fn create(c: &Case, id: &str, slug: &str) -> Value {
    let out = new_command(c, &c.project, id, slug, true).output().unwrap();
    success(&out);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn success(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn check(c: &Case, id: &str) -> Value {
    let out = command(c)
        .args(["item", "check"])
        .arg(&c.project)
        .args([id, "--json"])
        .output()
        .unwrap();
    success(&out);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn file(id: &str, slug: &str) -> String {
    format!("docs/items/item-{id}-{slug}.md")
}
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Folder,
    File(Vec<u8>),
    Link(PathBuf),
}
fn tree(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn visit(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, Entry>) {
        let meta = fs::symlink_metadata(path).unwrap();
        let entry = if meta.file_type().is_symlink() {
            Entry::Link(fs::read_link(path).unwrap())
        } else if meta.is_dir() {
            for child in fs::read_dir(path).unwrap() {
                visit(root, &child.unwrap().path(), out);
            }
            Entry::Folder
        } else {
            Entry::File(fs::read(path).unwrap())
        };
        out.insert(path.strip_prefix(root).unwrap().into(), entry);
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
#[allow(clippy::too_many_arguments)]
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
            json!({"args":args,"by":json_name!(),"code":code,"command":"item new","lines":message.lines().collect::<Vec<_>>(),"next":next,"schema":concat!(json_name!(),"-error"),"text":message,"version":1,"what":what,"why":why})
        );
    } else {
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), format!("{message}\n"));
    }
}
fn usage(out: Output, json_mode: bool) {
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    if json_mode {
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["schema"], concat!(json_name!(), "-error"));
        assert_eq!(v["version"], 1);
        assert_eq!(v["command"], "item new");
        assert_eq!(v["code"], "usage");
        assert_eq!(v["text"], USAGE.trim_end());
    } else {
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), USAGE);
    }
}
#[test]
fn the_json_document_matches_its_golden_file() {
    let c = Case::new("105-golden");
    let out = new_command(&c, &c.project, "160", SLUG, true)
        .output()
        .unwrap();
    success(&out);
    assert_eq!(
        fs::read_to_string(c.project.join(file("160", SLUG))).unwrap(),
        template("160", TITLE)
    );
    let got = text(&out.stdout).replace(c.root.to_str().unwrap(), "<root>");
    let expected = include_str!("fixtures/json-v1/shipmaster-item-new.json");
    if got != expected {
        let seen = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(concat!(json_name!(), "-item-new.seen.json"));
        fs::write(&seen, &got).unwrap();
        panic!("item-new v1 changed; output in {}", seen.display());
    }
}
#[test]
fn the_new_file_is_the_template_of_the_house_form() {
    let c = Case::new("105-template");
    let long = "x".repeat(60);
    let long_title = format!("X{}", "x".repeat(59));
    for (id, slug, title) in [
        ("160", SLUG, TITLE),
        ("a_1", "x", "X"),
        ("7", "9-lives", "9 lives"),
        ("8", long.as_str(), long_title.as_str()),
    ] {
        let v = create(&c, id, slug);
        assert_eq!(v["item"], id);
        assert_eq!(v["file"], file(id, slug));
        assert_eq!(v["title"], title);
        assert_eq!(
            fs::read(c.project.join(file(id, slug))).unwrap(),
            template(id, title).as_bytes()
        );
    }
}
const GAPS: &[&str] = &[
    "lane",
    "area",
    "problem",
    "signal",
    "process",
    "criteria",
    "choices",
    "frozen_interface",
    "placeholders",
    "gate_anchor",
    "gate_result",
    "gate_lines",
    "gate_cases",
    "adversarial",
];
fn assert_parts(v: &Value, gaps: &[&str], mechanical: bool) {
    assert_eq!(v["ready"]["gaps"], json!(gaps));
    assert_eq!(v["ready"]["owners"], json!(["owner", "pm", "prep"]));
    assert_eq!(v["ready"]["complete"], false);
    let rows = v["requirements"].as_array().unwrap();
    let golden: Value =
        serde_json::from_str(include_str!("fixtures/json-v1/shipmaster-item-check.json")).unwrap();
    assert_eq!(rows.len(), 23);
    for (r, expected) in rows.iter().zip(golden["requirements"].as_array().unwrap()) {
        assert_eq!(r["code"], expected["code"]);
        assert_eq!(r["owner"], expected["owner"]);
        assert_eq!(r["field"], expected["field"]);
        let code = r["code"].as_str().unwrap();
        let applies = !(mechanical
            && [
                "choices",
                "frozen_interface",
                "gate_cases",
                "cases_over",
                "adversarial",
            ]
            .contains(&code));
        assert_eq!(r["applies"], applies, "{r}");
        let met = if !applies || ["lines_over", "cases_over"].contains(&code) {
            Value::Null
        } else {
            json!(!gaps.contains(&code))
        };
        assert_eq!(r["met"], met, "{r}");
        assert_eq!(r["gap"].is_string(), met == false, "{r}");
    }
}
#[test]
fn item_check_lists_exactly_the_gaps_the_template_leaves() {
    let c = Case::new("105-gaps");
    create(&c, "160", SLUG);
    let v = check(&c, "160");
    assert_parts(&v, GAPS, false);
    assert!(v["lane"].is_null());
    assert!(v["source"].is_null());
    let placeholders = v["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "placeholders")
        .unwrap();
    assert_eq!(
        placeholders["gap"],
        "5 <fill:...> markers left\n<fill: what goes here>"
    );
    let last = format!(
        "{} item check: item 160 is not ready: 14 gaps in {}",
        me!(),
        file("160", SLUG)
    );
    assert_eq!(v["text"], last);
    let out = command(&c)
        .args(["item", "check"])
        .arg(&c.project)
        .arg("160")
        .output()
        .unwrap();
    success(&out);
    assert_eq!(text(&out.stdout).lines().last(), Some(last.as_str()));
    fs::write(
        c.project.join(file("160", SLUG)),
        template("160", TITLE).replace(FIRST_MARKER, "Lane: mechanical\nArea: docs"),
    )
    .unwrap();
    let v = check(&c, "160");
    assert_eq!(v["lane"], "mechanical");
    assert_parts(
        &v,
        &[
            "problem",
            "signal",
            "process",
            "criteria",
            "placeholders",
            "gate_anchor",
            "gate_result",
            "gate_lines",
        ],
        true,
    );
    for (id, slug) in [("161", "item-161"), ("162", "162")] {
        create(&c, id, slug);
        let mut gaps = vec!["title_is_id"];
        gaps.extend_from_slice(GAPS);
        assert_parts(&check(&c, id), &gaps, false);
    }
}
#[test]
fn the_text_view_names_the_file_and_the_check_to_run() {
    let c = Case::new("105-text");
    for (i, name) in ["project with spaces", "it's here", "prøject ✓"]
        .iter()
        .enumerate()
    {
        let project = c.root.join(name);
        fs::create_dir_all(&project).unwrap();
        let path = PathBuf::from("..").join(name);
        let canonical = project.canonicalize().unwrap();
        let check_command = format!("{} item check {} 160", me!(), support::quote(&canonical));
        let first = format!(
            "{} item new: wrote {} in {}",
            me!(),
            file("160", SLUG),
            canonical.display()
        );
        let out = new_command(&c, &path, "160", SLUG, false).output().unwrap();
        success(&out);
        assert_eq!(
            text(&out.stdout),
            format!(
                "{first}\nNext: fill it in, then run {check_command} to see what it still needs\n"
            )
        );
        fs::remove_file(project.join(file("160", SLUG))).unwrap();
        let out = new_command(&c, &path, "160", SLUG, true).output().unwrap();
        success(&out);
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["project"], json!(canonical));
        assert_eq!(v["check_command"], check_command);
        assert_eq!(v["text"], first);
        assert_eq!(
            fs::read_to_string(project.join(file("160", SLUG))).unwrap(),
            template("160", TITLE)
        );
        if i == 0 {
            let link = c.root.join("project-link");
            symlink(&project, &link).unwrap();
            let out = new_command(&c, &link, "163", "through-link", true)
                .output()
                .unwrap();
            success(&out);
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(v["project"], json!(canonical));
            assert!(project.join(file("163", "through-link")).is_file());
        }
    }
}
fn taken(out: Output, path: &str, files: &str, json_mode: bool) {
    refusal(
        out,
        "item_id_taken",
        json!({"path":path,"item":"160","files":files}),
        &format!("item 160 already has an item file in {path}: {files}"),
        &format!(
            "{} item new never overwrites a file, and an id must name one file in docs/items",
            me!()
        ),
        "edit that file, or give an id that has no file in docs/items",
        json_mode,
    );
}
#[test]
fn an_id_that_has_a_file_is_refused_and_nothing_is_written() {
    for kind in 0..6 {
        let c = Case::new(&format!("105-taken-{kind}"));
        fs::create_dir_all(c.project.join("docs/items")).unwrap();
        let name = if kind == 0 {
            file("160", SLUG)
        } else {
            file("160", "taken")
        };
        let entry = c.project.join(&name);
        match kind {
            0 => fs::write(&entry, "keep these bytes\n").unwrap(),
            1 => fs::write(&entry, "# Item 160: A title only\n").unwrap(),
            2 => symlink(c.root.join("missing"), &entry).unwrap(),
            3 => fs::create_dir(&entry).unwrap(),
            4 => symlink(&c.home, &entry).unwrap(),
            _ => fs::write(&entry, "").unwrap(),
        }
        let before = tree(&c.root);
        for json_mode in [false, true] {
            let out = new_command(&c, &c.project, "160", SLUG, json_mode)
                .output()
                .unwrap();
            taken(out, c.project.to_str().unwrap(), &name, json_mode);
            assert_eq!(tree(&c.root), before);
        }
    }
    let c = Case::new("105-taken-sorted");
    c.write("docs/items/item-160-z.md", "z");
    c.write("docs/items/item-160-a.md", "a");
    let path = "../project with spaces";
    let before = tree(&c.root);
    for json_mode in [false, true] {
        let out = new_command(&c, Path::new(path), "160", SLUG, json_mode)
            .output()
            .unwrap();
        taken(
            out,
            path,
            "docs/items/item-160-a.md, docs/items/item-160-z.md",
            json_mode,
        );
        assert_eq!(tree(&c.root), before);
    }
    c.write("docs/items/item-1600-x.md", "x");
    c.write("docs/items/item-16.md", "x");
    for id in ["16", "1"] {
        create(&c, id, "free");
    }
}
#[test]
fn a_project_that_is_not_a_folder_is_refused() {
    let c = Case::new("105-project");
    let plain = c.root.join("file");
    fs::write(&plain, "keep").unwrap();
    let link = c.root.join("dangling");
    symlink(c.root.join("absent"), &link).unwrap();
    let before = tree(&c.root);
    for project in [
        c.root.join("absent"),
        plain,
        link,
        PathBuf::from("../missing-relative"),
    ] {
        let path = project.to_str().unwrap();
        for json_mode in [false, true] {
            let out = new_command(&c, &project, "160", SLUG, json_mode)
                .output()
                .unwrap();
            refusal(
                out,
                "project_not_found",
                json!({"path":path}),
                &format!("project {path} is not a folder"),
                &format!(
                    "{} item new writes the item file in the project's folder",
                    me!()
                ),
                &format!(
                    "give the path of the project's folder, as for {} run",
                    me!()
                ),
                json_mode,
            );
            assert_eq!(tree(&c.root), before);
        }
    }
}
#[test]
fn a_call_in_another_form_gets_the_usage_line() {
    let c = Case::new("105-usage");
    let p = c.project.to_str().unwrap();
    let long_id = "a".repeat(41);
    let long_slug = "a".repeat(61);
    let mut forms = vec![
        vec!["item", "new"],
        vec!["item", "new", p],
        vec!["item", "new", p, "160"],
        vec!["item", "new", p, "160", SLUG, "extra"],
    ];
    for id in ["9-01", "Item160", "_160", long_id.as_str()] {
        forms.push(vec!["item", "new", p, id, SLUG]);
    }
    for slug in [
        "",
        "A-person",
        "a_person",
        "a--person",
        "a-",
        "a.md",
        "a/b",
        "a b",
        "pérson",
        long_slug.as_str(),
    ] {
        forms.push(vec!["item", "new", p, "160", slug]);
    }
    for flag in ["--bogus", "--json=1", "-a"] {
        forms.push(vec!["item", "new", p, "160", flag]);
    }
    assert_eq!(forms.len(), 21);
    let before = tree(&c.root);
    for args in forms {
        for json_mode in [false, true] {
            let mut cmd = command(&c);
            cmd.args(&args);
            if json_mode {
                cmd.arg("--json");
            }
            usage(cmd.output().unwrap(), json_mode);
            assert_eq!(tree(&c.root), before, "{args:?}");
        }
    }
    for json_mode in [false, true] {
        let mut cmd = command(&c);
        cmd.arg("item");
        if json_mode {
            // --json before new must also select this command's usage document.
            cmd.arg("--json");
        }
        cmd.args(["new", p, "160"]).arg(OsStr::from_bytes(b"-\xff"));
        usage(cmd.output().unwrap(), json_mode);
        let mut cmd = command(&c);
        cmd.args(["item", "new", p, "160"])
            .arg(OsStr::from_bytes(b"slug\xff"));
        if json_mode {
            cmd.arg("--json");
        }
        refusal(
            cmd.output().unwrap(),
            "argument_not_utf8",
            json!({"argument":"slug�"}),
            "argument slug� is not UTF-8",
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
        assert_eq!(tree(&c.root), before);
    }
    let id = "a".repeat(40);
    let slug = "b".repeat(60);
    let out = command(&c)
        .args(["item", "--json", "new", "--json", p, &id, &slug, "--json"])
        .output()
        .unwrap();
    success(&out);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["item"], id);
    assert_eq!(v["file"], file(&id, &slug));
    assert_eq!(
        fs::read_to_string(c.project.join(file(&id, &slug))).unwrap(),
        template(&id, &format!("B{}", "b".repeat(59)))
    );
}
#[test]
fn inside_an_agent_session_it_refuses_before_it_reads_or_writes() {
    let c = Case::new("105-session");
    let empty = c.root.join("empty-project");
    fs::create_dir(&empty).unwrap();
    c.write("docs/items/item-160-taken.md", "keep");
    let before = tree(&c.root);
    let settings: &[&[(&str, &str)]] = &[
        &[("SHIPMASTER_SESSION", "160")],
        &[("SHIPMASTER_SESSION", "")],
        &[("ORQ_SESSION", "160")],
        &[("ORQ_SESSION", "")],
        &[("SHIPMASTER_SESSION", "1"), ("ORQ_SESSION", "1")],
    ];
    for setting in settings {
        for project in [&empty, &c.root.join("missing"), &c.project] {
            for json_mode in [false, true] {
                let out = new_command(&c, project, "160", SLUG, json_mode)
                    .envs(setting.iter().copied())
                    .output()
                    .unwrap();
                refusal(
                    out,
                    "item_in_agent_session",
                    json!({}),
                    &format!(
                        "{} item new does not run inside an agent session that shipmaster started",
                        me!()
                    ),
                    "SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never writes a card for a person",
                    &format!(
                        "run {} item new from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run {} item new again",
                        me!(),
                        me!()
                    ),
                    json_mode,
                );
                assert_eq!(tree(&c.root), before);
            }
        }
        for json_mode in [false, true] {
            let mut cmd = command(&c);
            cmd.args(["item", "new"]).envs(setting.iter().copied());
            if json_mode {
                cmd.arg("--json");
            }
            usage(cmd.output().unwrap(), json_mode);
            assert_eq!(tree(&c.root), before);
        }
    }
}
#[test]
fn it_writes_the_one_file_and_never_commits() {
    let c = Case::new("105-only-file");
    let mut expected = tree(&c.root);
    create(&c, "160", SLUG);
    let relative = c.project.strip_prefix(&c.root).unwrap();
    for folder in ["docs", "docs/items"] {
        expected.insert(relative.join(folder), Entry::Folder);
    }
    expected.insert(
        relative.join(file("160", SLUG)),
        Entry::File(template("160", TITLE).into_bytes()),
    );
    assert_eq!(tree(&c.root), expected);
    assert!(!c.project.join(".git").exists());
    let c = Case::new("105-no-commit");
    c.init();
    c.write("README.md", "baseline\n");
    // Keep docs/items tracked so status names the new file rather than its parent folder.
    c.write("docs/items/.keep", "");
    c.git(&["add", "--all"]);
    c.git(&["commit", "-m", "baseline"]);
    let head = c.git(&["rev-parse", "HEAD"]);
    let index = fs::read(c.project.join(".git/index")).unwrap();
    let mut expected = tree(&c.root);
    create(&c, "160", SLUG);
    expected.insert(
        c.project
            .strip_prefix(&c.root)
            .unwrap()
            .join(file("160", SLUG)),
        Entry::File(template("160", TITLE).into_bytes()),
    );
    assert_eq!(tree(&c.root), expected);
    assert_eq!(fs::read(c.project.join(".git/index")).unwrap(), index);
    assert_eq!(c.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(
        c.git(&["status", "--porcelain"]),
        format!("?? {}", file("160", SLUG))
    );
}
fn write_failure(out: Output, c: &Case, reason: &str, prefix: bool, json_mode: bool) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let why = if prefix {
        let got = if json_mode {
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            v["why"].as_str().unwrap().to_owned()
        } else {
            text(&out.stderr)
                .lines()
                .nth(1)
                .unwrap()
                .strip_prefix("Why: ")
                .unwrap()
                .to_owned()
        };
        assert!(got.starts_with(reason), "{got:?}");
        assert!(got.len() > reason.len(), "OS reason is missing: {got:?}");
        got
    } else {
        reason.into()
    };
    let path = c.project.to_str().unwrap();
    let file = file("160", SLUG);
    refusal(
        out,
        "item_write_failed",
        json!({"path":path,"file":file}),
        &format!("{} item new cannot write {file} in {path}", me!()),
        &why,
        &format!(
            "fix what the Why line says, then run {} item new again",
            me!()
        ),
        json_mode,
    );
}
#[test]
fn a_folder_it_cannot_write_is_refused_and_leaves_nothing() {
    for kind in 0..4 {
        let c = Case::new(&format!("105-write-{kind}"));
        let docs = c.project.join("docs");
        let items = docs.join("items");
        let outside = c.root.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::create_dir(&docs).unwrap();
        match kind {
            0 => symlink(&outside, &items).unwrap(),
            1 => fs::write(&items, "keep\n").unwrap(),
            2 => fs::set_permissions(&docs, fs::Permissions::from_mode(0o555)).unwrap(),
            _ => {
                fs::create_dir(&items).unwrap();
                fs::set_permissions(&items, fs::Permissions::from_mode(0o555)).unwrap();
            }
        }
        let before = tree(&c.root);
        let reason = match kind {
            0 | 1 => "docs/items is not a folder inside the project's folder",
            2 => "creating docs/items failed: ",
            _ => "creating the file failed: ",
        };
        // Restore permissions before any assertion can panic, including at RED.
        let outputs: Vec<_> = [false, true]
            .into_iter()
            .map(|json_mode| {
                (
                    json_mode,
                    new_command(&c, &c.project, "160", SLUG, json_mode)
                        .output()
                        .unwrap(),
                )
            })
            .collect();
        let after = tree(&c.root);
        if kind == 2 {
            fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
        }
        if kind == 3 {
            fs::set_permissions(&items, fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(after, before);
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        for (json_mode, out) in outputs {
            write_failure(out, &c, reason, kind >= 2, json_mode);
        }
    }
}
