//! Item 106: a person marks a card ready through the frozen command line.
#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const USAGE: &str = concat!(
    me!(),
    ": usage: ",
    me!(),
    " item ready <project> <id> [--json]\n"
);
const GIVE: &str = "; or give shipmaster an installation queue: shipmaster queue import moves a listed queue file there, and shipmaster project add <path> adds a project to it";
const CARD: &str = "docs/items/item-901-w.md";
struct F {
    c: Case,
    file: PathBuf,
    anchor: String,
}
impl F {
    fn new(name: &str) -> Self {
        let c = Case::new(&format!("106-{name}"));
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
        let file = c.root.join("my queues/q.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::create_dir_all(c.home.join(".shipmaster")).unwrap();
        fs::write(
            c.home.join(".shipmaster/queues"),
            format!("{}\n", file.display()),
        )
        .unwrap();
        let f = Self { c, file, anchor };
        for id in ["901", "902", "903", "904"] {
            f.card(id, &f.anchor);
        }
        f.commit("cards");
        f.queue("[queue]\nnow = [\"p1 900\"]\nnext = [\"p1 901\"]\nlater = []\n");
        f
    }
    fn card(&self, id: &str, anchor: &str) {
        self.c.write(&format!("docs/items/item-{id}-w.md"), &format!("# Item {id}: A person reads the card\n\nLane: behavior\nArea: a{id}\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: {anchor}\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n"));
    }
    fn commit(&self, msg: &str) {
        self.c.git(&["add", "."]);
        self.c.git(&["commit", "-m", msg]);
    }
    fn header(&self) -> String {
        format!("[projects.p1]\npath = {}\n", json!(self.c.project))
    }
    fn queue(&self, tail: &str) {
        fs::write(&self.file, self.header() + tail).unwrap();
    }
    fn command(&self, project: &str, id: &str, j: bool) -> Command {
        let mut cmd = self.c.clean_command(Path::new(BIN), &self.c.project);
        cmd.env("PATH", self.c.root.join("bin"))
            .args(["item", "ready", project, id]);
        if j {
            cmd.arg("--json");
        }
        cmd
    }
    fn run(&self, id: &str, j: bool) -> Output {
        run(self.command("p1", id, j))
    }
    fn doc(&self, id: &str) -> Value {
        doc(&self.run(id, true))
    }
    fn folder(&self) -> PathBuf {
        PathBuf::from(format!("{}.orq", self.file.display()))
    }
    fn install(&self) -> PathBuf {
        let p = self.c.root.join("data home/queue/queue.toml");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::copy(&self.file, &p).unwrap();
        p
    }
    fn installed(&self, id: &str, j: bool, cwd: &Path) -> Command {
        let mut cmd = self.command("p1", id, j);
        cmd.current_dir(cwd)
            .env("SHIPMASTER_HOME", self.c.root.join("data home"));
        cmd
    }
}
impl Drop for F {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(!self.c.root.join("ran").exists(), "an external tool ran");
        }
    }
}
fn run(mut cmd: Command) -> Output {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= until {
            child.kill().unwrap();
            panic!(
                "command did not finish: {:?}",
                child.wait_with_output().unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn doc(out: &Output) -> Value {
    ok(out);
    serde_json::from_slice(&out.stdout).unwrap()
}
#[allow(clippy::too_many_arguments)]
fn refusal(out: Output, code: &str, args: Value, what: &str, why: &str, next: &str, j: bool) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let message = format!("{} refused: {what}\nWhy: {why}\nNext: {next}", me!());
    if j {
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"args":args,"by":json_name!(),"code":code,"command":"item ready","lines":message.lines().collect::<Vec<_>>(),"next":next,"schema":concat!(json_name!(),"-error"),"text":message,"version":1,"what":what,"why":why})
        );
    } else {
        assert!(out.stdout.is_empty());
        assert_eq!(text(&out.stderr), format!("{message}\n"));
    }
}
fn error(out: &Output, code: &str) -> Value {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema"], concat!(json_name!(), "-error"));
    assert_eq!(v["command"], "item ready");
    assert_eq!(v["code"], code);
    v
}
fn usage(out: Output, j: bool) {
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    if j {
        assert!(out.stderr.is_empty());
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["schema"], concat!(json_name!(), "-error"));
        assert_eq!(v["version"], 1);
        assert_eq!(v["command"], "item ready");
        assert_eq!(v["code"], "usage");
        assert_eq!(v["text"], USAGE.trim_end());
    } else {
        assert!(out.stdout.is_empty());
        assert_eq!(text(&out.stderr), USAGE);
    }
}
fn first(file: &Path, id: &str, from: Option<&str>, n: usize) -> String {
    let action = match from {
        Some("now") => {
            return format!(
                "{} item ready: \"p1 {id}\" is already entry {n} of now in {}; nothing changed",
                me!(),
                file.display()
            );
        }
        Some(list) => format!("moved \"p1 {id}\" from {list}"),
        None => format!("added \"p1 {id}\", which was in no list,"),
    };
    format!(
        "{} item ready: {action} to the end of now in {}; it is entry {n} of now",
        me!(),
        file.display()
    )
}
fn second(file: &Path, running: bool, installation: bool) -> String {
    if running {
        let status = if installation {
            me!().to_owned() + " status"
        } else {
            format!("{} status {}", me!(), quote(file))
        };
        format!(
            "Next: a shipmaster queue runs on {} and reads it at its next plan, unless it plans no more (it runs with --once, or it stopped starting items); {status} shows whether the entry has started\n",
            file.display()
        )
    } else {
        format!(
            "Next: no shipmaster queue runs on {}; run {} start {} to start it\n",
            file.display(),
            me!(),
            quote(file)
        )
    }
}
fn fields(
    v: &Value,
    file: &Path,
    id: &str,
    from: Option<&str>,
    n: usize,
    running: bool,
    installation: bool,
) {
    let next = if running {
        if installation {
            format!("{} status", me!())
        } else {
            format!("{} status {}", me!(), quote(file))
        }
    } else {
        format!("{} start {}", me!(), quote(file))
    };
    assert_eq!(
        v,
        &json!({"schema":concat!(json_name!(),"-item-ready"),"version":1,"file":file,"project":"p1","item":id,"from":from,"changed":from != Some("now"),"position":n,"queue_runs":running,"next_command":next,"text":first(file,id,from,n)})
    );
}
fn hold(path: &Path) -> File {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .unwrap();
    f.try_lock().unwrap();
    f
}
fn files(root: &Path) -> Vec<PathBuf> {
    fn visit(root: &Path, p: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(p).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                visit(root, &e.path(), out);
            } else {
                out.push(e.path().strip_prefix(root).unwrap().to_owned());
            }
        }
    }
    let mut out = vec![];
    visit(root, root, &mut out);
    out.sort();
    out
}
#[test]
fn the_json_document_matches_its_golden_file() {
    let f = F::new("golden");
    let out = f.run("901", true);
    ok(&out);
    let got = text(&out.stdout).replace(f.c.root.to_str().unwrap(), "<root>");
    let expected = include_str!("fixtures/json-v1/shipmaster-item-ready.json");
    if got != expected {
        let seen = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(concat!(json_name!(), "-item-ready.seen.json"));
        fs::write(&seen, got).unwrap();
        panic!("item-ready v1 changed; output in {}", seen.display());
    }
}
#[test]
fn a_ready_card_moves_from_next_or_later_to_the_end_of_now() {
    let f = F::new("moves");
    let before = "# lists\n[queue]\nnow = [\n  \"p1 900\", # old\n]\nnext = [\n  \"p1 901\", # first\n  \"p1 902\", # stays\n]\nlater = [\n  \"p1 903\", # later\n  \"q 904\", # other project\n]\n# tail\n";
    let header = f.header() + &format!("[projects.q]\npath = {}\n", json!(f.c.home));
    fs::write(&f.file, header.clone() + before).unwrap();
    let out = f.run("901", false);
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}",
            first(&f.file, "901", Some("next"), 2),
            second(&f.file, false, false)
        )
    );
    let after = before
        .replace("  \"p1 901\", # first\n", "")
        .replace("# old\n", "# old\n  \"p1 901\", # first\n");
    assert_eq!(
        fs::read_to_string(&f.file).unwrap(),
        header.clone() + &after
    );
    fields(
        &f.doc("903"),
        &f.file,
        "903",
        Some("later"),
        3,
        false,
        false,
    );
    let after = after
        .replace("  \"p1 903\", # later\n", "")
        .replace("# first\n", "# first\n  \"p1 903\", # later\n");
    assert_eq!(
        fs::read_to_string(&f.file).unwrap(),
        header.clone() + &after
    );
    fields(&f.doc("904"), &f.file, "904", None, 4, false, false);
    let after = after.replace("# later\n", "# later\n  \"p1 904\",\n");
    assert_eq!(fs::read_to_string(&f.file).unwrap(), header + &after);
}
#[test]
fn an_entry_already_in_now_stays_and_nothing_changes() {
    let f = F::new("idempotent");
    f.queue("[queue]\nnow = [\"p1  902\", \"p1 901\"]\nnext = []\n");
    let before = fs::read(&f.file).unwrap();
    let ino = fs::metadata(&f.file).unwrap().ino();
    for _ in 0..2 {
        for (id, position) in [("902", 1), ("901", 2)] {
            for j in [false, true] {
                let out = f.run(id, j);
                ok(&out);
                if j {
                    fields(&doc(&out), &f.file, id, Some("now"), position, false, false);
                } else {
                    assert_eq!(
                        text(&out.stdout),
                        format!(
                            "{}\n{}",
                            first(&f.file, id, Some("now"), position),
                            second(&f.file, false, false)
                        )
                    );
                }
                assert_eq!(fs::read(&f.file).unwrap(), before);
                assert_eq!(fs::metadata(&f.file).unwrap().ino(), ino);
            }
        }
    }
    assert_eq!(files(&f.folder()), [PathBuf::from("queue-edit.lock")]);
}
fn not_ready(
    f: &F,
    out: Output,
    codes: &str,
    texts: &str,
    j: bool,
    file: &Path,
    installation: bool,
) {
    let status = if installation {
        format!("{} status", me!())
    } else {
        format!("{} status {}", me!(), quote(file))
    };
    refusal(
        out,
        "item_not_ready",
        json!({"file":file,"project":"p1","item":"901","blocked_by":codes}),
        &format!("item 901 of project p1 cannot be marked ready: {codes}"),
        texts,
        &format!(
            "run {} item check {} 901 and {status} to see what blocks it, fix that, then run {} item ready p1 901 again",
            me!(),
            quote(&f.c.project),
            me!()
        ),
        j,
    );
}
#[test]
fn a_card_that_cannot_be_marked_is_refused_and_nothing_is_written() {
    for kind in 0..4 {
        let f = F::new(&format!("blocked-{kind}"));
        let (codes, texts): (String, String) = match kind {
            0 => {
                f.c.write(CARD, "# Item 901: A person reads the card\n");
                f.commit("gaps");
                ("not_ready".into(), "the card has 13 gaps".into())
            }
            1 => {
                f.c.git(&["switch", "-c", "side"]);
                f.c.write("side.rs", "side");
                f.commit("side");
                let side = f.c.git(&["rev-parse", "HEAD"]);
                f.c.git(&["switch", "main"]);
                f.card("901", &side);
                (
                    "differs_from_main, anchor_not_on_main".into(),
                    format!(
                        "{CARD} differs from the file on main; pull main first, then land this file by a PR or take the file from main, and check again; the anchor {side} is not a commit on main; pull main first, and if it is still not there, run the pre-RED gate again from main"
                    ),
                )
            }
            2 => {
                f.c.git(&["branch", "item/901-w"]);
                (
                    "item_started".into(),
                    "item 901 has started: branch item/901-w exists".into(),
                )
            }
            _ => {
                f.queue("[queue]\nnow = [\"p1 901\"]\n");
                f.c.write(".git/orq/journal.jsonl",&format!("{}\n",json!({"v":1,"kind":"merged","item":"901","at":"2026-12-10T11:00:00.000Z","pr":7,"head":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","merge_commit":"cccccccccccccccccccccccccccccccccccccccc","branch":"item/901-w","lock":null})));
                (
                    "item_finished".into(),
                    "item 901 is done: the journal has its merge".into(),
                )
            }
        };
        let before = fs::read(&f.file).unwrap();
        for j in [false, true] {
            not_ready(&f, f.run("901", j), &codes, &texts, j, &f.file, false);
            assert_eq!(fs::read(&f.file).unwrap(), before);
            assert!(!f.folder().exists());
        }
    }
    let f = F::new("item-lock");
    let held = hold(&f.folder().join("items/p1-901.lock"));
    let before = fs::read(&f.file).unwrap();
    for j in [false, true] {
        not_ready(
            &f,
            f.run("901", j),
            "item_started",
            "item 901 has started: a shipmaster queue holds its item lock",
            j,
            &f.file,
            false,
        );
        assert_eq!(fs::read(&f.file).unwrap(), before);
    }
    drop(held);
    fields(&f.doc("901"), &f.file, "901", Some("next"), 2, false, false);
}
#[test]
fn it_finds_the_queue_file_as_wait_does() {
    let f = F::new("find");
    let list = f.c.home.join(".shipmaster/queues");
    let before = fs::read(&f.file).unwrap();
    for empty in [false, true] {
        if empty {
            fs::write(&list, "\n # empty\n").unwrap();
        } else {
            fs::remove_file(&list).unwrap();
        }
        for j in [false, true] {
            refusal(
                f.run("901", j),
                "queue_file_not_listed",
                json!({}),
                &format!(
                    "{} item ready finds no installation queue and no queue file in {}",
                    me!(),
                    list.display()
                ),
                &format!(
                    "it uses the installation queue, {}, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither",
                    f.c.root.join("shipmaster-home/queue/queue.toml").display()
                ),
                &format!(
                    "run {} start <file> once with the queue file's path, which adds it to the list and starts its items, then run {} item ready again from the project's folder{GIVE}",
                    me!(),
                    me!()
                ),
                j,
            );
        }
    }
    let mut cmd = f.command("p1", "901", true);
    cmd.env_remove("HOME").env_remove("SHIPMASTER_HOME");
    let v = error(&run(cmd), "queue_file_not_listed");
    assert_eq!(
        v["what"],
        format!(
            "{} item ready finds no installation queue and no queue file in $HOME/.shipmaster/queues",
            me!()
        )
    );
    assert_eq!(
        v["why"],
        "it uses the installation queue, queue/queue.toml in shipmaster's data folder, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither"
    );
    fs::write(&list, format!("{}\n", f.file.display())).unwrap();
    let mut cmd = f.command("p1", "901", true);
    cmd.current_dir(&f.c.home);
    let v = error(&run(cmd), "queue_file_not_listed");
    assert_eq!(
        v["next"],
        format!(
            "run {} item ready from the folder of a project the queue file names; if the list does not have the file, shipmaster start <file> adds it, and also starts its items{GIVE}",
            me!()
        )
    );
    let other = f.file.with_file_name("other.toml");
    fs::copy(&f.file, &other).unwrap();
    fs::write(
        &list,
        format!("{}\n{}\n", f.file.display(), other.display()),
    )
    .unwrap();
    let v = error(&f.run("901", true), "queue_file_not_listed");
    assert_eq!(
        v["next"],
        format!(
            "remove every line that leads to the old one from the list, then run {} item ready again{GIVE}",
            me!()
        )
    );
    assert_eq!(fs::read(&f.file).unwrap(), before);
    let link = f.file.with_file_name("link.toml");
    symlink(&f.file, &link).unwrap();
    fs::write(&list, format!("{}\n", link.display())).unwrap();
    let mut cmd = f.command("p1", "901", false);
    cmd.current_dir(f.c.project.join("docs/items"));
    let out = run(cmd);
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}",
            first(&f.file, "901", Some("next"), 2),
            second(&f.file, false, false)
        )
    );
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
    assert_ne!(fs::read(&f.file).unwrap(), before);
}
fn write_failed(out: Output, file: &Path, reason: &str, j: bool) {
    refusal(
        out,
        "queue_write_failed",
        json!({"file":file}),
        &format!(
            "{} item ready cannot write queue file {}",
            me!(),
            file.display()
        ),
        reason,
        &format!(
            "fix what the Why line says, then run {} item ready again; the queue file is as it was",
            me!()
        ),
        j,
    );
}
#[test]
fn a_project_or_file_it_cannot_use_is_refused() {
    let f = F::new("unusable");
    let before = fs::read(&f.file).unwrap();
    for j in [false, true] {
        refusal(
            run(f.command("p2", "901", j)),
            "queue_project_unknown",
            json!({"file":f.file,"project":"p2"}),
            &format!("project p2 is not in queue file {}", f.file.display()),
            "shipmaster item ready moves an entry of a project the queue file names, and it names p1",
            "name one of its projects, or add [projects.p2] to the queue file",
            j,
        );
        refusal(
            f.run("999", j),
            "item_file_missing",
            json!({"path":f.c.project,"item":"999"}),
            &format!("item 999 has no item file in {}", f.c.project.display()),
            "shipmaster item check reads docs/items/item-999-*.md in the project's folder, and there is none",
            "write that file, or give the id of an item that has one",
            j,
        );
        assert_eq!(fs::read(&f.file).unwrap(), before);
    }
    for (tail, reason) in [
        (
            "[queue]\nnext = [\"p1 901\"]\n",
            "it has no now list; add now = [] to its [queue] table",
        ),
        (
            "[queue]\nnow = []\nnext = [\n \"p1 901\"\n , \"p1 902\"\n]\n",
            "the edited file failed the check in memory: not TOML: invalid array expected `]`",
        ),
    ] {
        f.queue(tail);
        let before = fs::read(&f.file).unwrap();
        for j in [false, true] {
            write_failed(f.run("901", j), &f.file, reason, j);
            assert_eq!(fs::read(&f.file).unwrap(), before);
        }
    }
    f.queue("[queue]\nnow = [\"p1 901\"]\nnext = [\"p1 901\"]\n");
    let before = fs::read(&f.file).unwrap();
    let v = error(&f.run("901", true), "queue_file_not_listed");
    assert!(
        v["why"]
            .as_str()
            .unwrap()
            .ends_with("queue.next entry `p1 901` repeats `p1 901` of queue.now"),
        "{v}"
    );
    assert_eq!(fs::read(&f.file).unwrap(), before);
}
#[test]
fn a_call_in_another_form_gets_the_usage_line() {
    let f = F::new("usage");
    let before = fs::read(&f.file).unwrap();
    for args in [
        vec!["item", "ready"],
        vec!["item", "ready", "p1"],
        vec!["item", "ready", "p1", "901", "x"],
        vec!["item", "ready", "p1", "9-01"],
        vec!["item", "ready", "P1", "901"],
        vec!["item", "ready", "p_1", "901"],
        vec!["item", "ready", "p1", "901", "--bogus"],
        vec!["item", "-x", "ready", "p1", "901"],
        vec!["item", "ready", "p1", "--json=1", "901"],
    ] {
        for j in [false, true] {
            let mut cmd = f.c.clean_command(Path::new(BIN), &f.c.project);
            cmd.env("PATH", f.c.root.join("bin")).args(&args);
            if j {
                cmd.arg("--json");
            }
            usage(run(cmd), j);
        }
    }
    for j in [false, true] {
        let mut cmd = f.c.clean_command(Path::new(BIN), &f.c.project);
        cmd.env("PATH", f.c.root.join("bin"))
            .args(["item", "ready"])
            .arg(OsStr::from_bytes(b"p\xff"))
            .arg("901");
        if j {
            cmd.arg("--json");
        }
        refusal(
            run(cmd),
            "argument_not_utf8",
            json!({"argument":"p�"}),
            "argument p� is not UTF-8",
            "shipmaster reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8",
            "give that argument in UTF-8 (rename the file or folder if its name is not), then run shipmaster again",
            j,
        );
        let mut cmd = f.command("p1", "901", j);
        cmd.arg(OsStr::from_bytes(b"-\xff"));
        usage(run(cmd), j);
    }
    assert_eq!(fs::read(&f.file).unwrap(), before);
}
fn session(out: Output, j: bool) {
    refusal(
        out,
        "item_in_agent_session",
        json!({}),
        "shipmaster item ready does not run inside an agent session that shipmaster started",
        "SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person",
        "run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item ready again",
        j,
    );
}
#[test]
fn inside_an_agent_session_it_refuses_before_it_reads() {
    let f = F::new("session");
    let before = fs::read(&f.file).unwrap();
    for key in ["SHIPMASTER_SESSION", "ORQ_SESSION"] {
        for value in ["1", ""] {
            for (p, id) in [("p1", "901"), ("missing", "999")] {
                for j in [false, true] {
                    let mut cmd = f.command(p, id, j);
                    cmd.env(key, value);
                    session(run(cmd), j);
                }
            }
            for j in [false, true] {
                let mut cmd = f.c.clean_command(Path::new(BIN), &f.c.project);
                cmd.env("PATH", f.c.root.join("bin"))
                    .env(key, value)
                    .args(["item", "ready"]);
                if j {
                    cmd.arg("--json");
                }
                usage(run(cmd), j);
            }
        }
    }
    assert_eq!(fs::read(&f.file).unwrap(), before);
    assert!(!f.folder().exists());
}
#[test]
fn two_calls_at_once_both_land_and_a_held_edit_lock_is_waited_for() {
    let f = F::new("concurrent");
    for _ in 0..10 {
        f.queue("[queue]\nnow = [\n]\nnext = [\n \"p1 901\",\n \"p1 902\",\n \"p1 903\",\n \"p1 904\",\n]\n");
        let children: Vec<_> = ["901", "902", "903", "904"]
            .iter()
            .map(|id| {
                f.command("p1", id, true)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in children {
            ok(&child.wait_with_output().unwrap());
        }
        let got = fs::read_to_string(&f.file).unwrap();
        assert!(got.ends_with("next = [\n]\n"), "{got}");
        for id in ["901", "902", "903", "904"] {
            assert_eq!(got.matches(&format!("\"p1 {id}\"")).count(), 1, "{got}");
        }
    }
    f.queue("[queue]\nnow = []\nnext = [\"p1 901\"]\n");
    let held = hold(&f.folder().join("queue-edit.lock"));
    let start = Instant::now();
    let mut child = f
        .command("p1", "901", true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let waiting = child.try_wait().unwrap();
    drop(held);
    let out = child.wait_with_output().unwrap();
    ok(&out);
    assert!(waiting.is_none(), "did not wait for the edit lock");
    assert!(start.elapsed() >= Duration::from_secs(1));
    fields(&doc(&out), &f.file, "901", Some("next"), 1, false, false);
}
#[test]
fn a_running_queue_keeps_its_lock_and_the_answer_says_so() {
    let f = F::new("running");
    let path = f.folder().join("queue.lock");
    let held = hold(&path);
    let out = f.run("901", false);
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}",
            first(&f.file, "901", Some("next"), 2),
            second(&f.file, true, false)
        )
    );
    fields(&f.doc("902"), &f.file, "902", None, 3, true, false);
    let probe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    assert!(probe.try_lock().is_err());
    drop(held);
    fields(&f.doc("903"), &f.file, "903", None, 4, false, false);
}
#[test]
fn the_file_keeps_its_mode_its_link_and_every_byte_outside_the_edit() {
    let f = F::new("bytes");
    let before = "# before\n[queue]\n# before now\nnow = [\n # inside now\n  \"p1 902\" # two\n # after last\n]\nnext = [\n # inside next\n    \"p1 901\" # mine\n # after moved\n]\n# tail";
    let after = "# before\n[queue]\n# before now\nnow = [\n # inside now\n  \"p1 902\", # two\n # after last\n    \"p1 901\", # mine\n]\nnext = [\n # inside next\n # after moved\n]\n# tail";
    fs::write(
        &f.file,
        format!("\u{feff}{}", (f.header() + before).replace('\n', "\r\n")),
    )
    .unwrap();
    fs::set_permissions(&f.file, fs::Permissions::from_mode(0o600)).unwrap();
    let link = f.file.with_file_name("link.toml");
    symlink(&f.file, &link).unwrap();
    fs::write(
        f.c.home.join(".shipmaster/queues"),
        format!("{}\n", link.display()),
    )
    .unwrap();
    fields(&f.doc("901"), &f.file, "901", Some("next"), 2, false, false);
    assert_eq!(
        fs::read(&f.file).unwrap(),
        format!("\u{feff}{}", (f.header() + after).replace('\n', "\r\n")).as_bytes()
    );
    assert_eq!(fs::metadata(&f.file).unwrap().mode() & 0o777, 0o600);
    assert_eq!(fs::read_link(&link).unwrap(), f.file);
    assert_eq!(
        files(f.file.parent().unwrap()),
        [
            PathBuf::from("link.toml"),
            PathBuf::from("q.toml"),
            PathBuf::from("q.toml.orq/queue-edit.lock")
        ]
    );
}
#[test]
fn the_installation_queue_comes_first_from_any_folder() {
    let f = F::new("installation");
    f.queue("[queue]\nnow = [\n  \"p1 900\",\n]\nnext = [\n  \"p1 901\", # mine\n]\n");
    let before = fs::read(&f.file).unwrap();
    let file = f.install();
    let out = run(f.installed("901", false, &f.c.home));
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}",
            first(&file, "901", Some("next"), 2),
            second(&file, false, true)
        )
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        f.header() + "[queue]\nnow = [\n  \"p1 900\",\n  \"p1 901\", # mine\n]\nnext = [\n]\n"
    );
    assert_eq!(fs::read(&f.file).unwrap(), before);
    assert_eq!(
        files(&f.c.root.join("data home")),
        [
            PathBuf::from("queue/queue.toml"),
            PathBuf::from("queue/queue.toml.orq/queue-edit.lock")
        ]
    );
    let folder = PathBuf::from(format!("{}.orq", file.display()));
    let held = hold(&folder.join("queue.lock"));
    let out = run(f.installed("902", false, &f.c.home));
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}",
            first(&file, "902", None, 3),
            second(&file, true, true)
        )
    );
    fields(
        &doc(&run(f.installed("903", true, &f.c.project))),
        &file,
        "903",
        None,
        4,
        true,
        true,
    );
    drop(held);
    fields(
        &doc(&run(f.installed("903", true, &f.c.project))),
        &file,
        "903",
        Some("now"),
        4,
        false,
        true,
    );
    let parent = f.c.root.join("parent-link");
    symlink(&f.c.root, &parent).unwrap();
    let mut cmd = f.installed("904", true, &f.c.home);
    cmd.env("SHIPMASTER_HOME", parent.join("data home"));
    fields(&doc(&run(cmd)), &file, "904", None, 5, false, true);
    assert_eq!(fs::read(&f.file).unwrap(), before);
}
#[test]
fn on_the_installation_queue_the_project_is_a_name_of_that_queue() {
    let f = F::new("installation-refusals");
    let file = f.install();
    fs::write(
        &f.file,
        format!(
            "[projects.p2]\npath = {}\n[queue]\nnow = []\n",
            json!(f.c.project)
        ),
    )
    .unwrap();
    let listed = fs::read(&f.file).unwrap();
    let before = fs::read(&file).unwrap();
    for j in [false, true] {
        let mut cmd = f.c.clean_command(Path::new(BIN), &f.c.home);
        cmd.env("PATH", f.c.root.join("bin"))
            .env("SHIPMASTER_HOME", f.c.root.join("data home"))
            .args(["item", "ready", "p2", "901"]);
        if j {
            cmd.arg("--json");
        }
        refusal(
            run(cmd),
            "queue_project_unknown",
            json!({"file":file,"project":"p2"}),
            &format!("project p2 is not in queue file {}", file.display()),
            "shipmaster item ready moves an entry of a project the queue file names, and it names p1",
            "name one of its projects, or add [projects.p2] to the queue file",
            j,
        );
    }
    f.c.git(&["branch", "item/901-w"]);
    for j in [false, true] {
        not_ready(
            &f,
            run(f.installed("901", j, &f.c.home)),
            "item_started",
            "item 901 has started: branch item/901-w exists",
            j,
            &file,
            true,
        );
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(!PathBuf::from(format!("{}.orq", file.display())).exists());
    f.c.git(&["branch", "-D", "item/901-w"]);
    fs::write(
        &file,
        f.header() + "[queue]\nnow = [\"p1 901\"]\nnext = [\"p1 901\"]\n",
    )
    .unwrap();
    let before = fs::read(&file).unwrap();
    let v = error(
        &run(f.installed("901", true, &f.c.home)),
        "queue_file_invalid",
    );
    assert_eq!(
        v["why"],
        "queue.next entry `p1 901` repeats `p1 901` of queue.now"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    fs::write(&file, f.header() + "[queue]\nnext = [\"p1 901\"]\n").unwrap();
    let before = fs::read(&file).unwrap();
    for j in [false, true] {
        write_failed(
            run(f.installed("901", j, &f.c.home)),
            &file,
            "it has no now list; add now = [] to its [queue] table",
            j,
        );
        assert_eq!(fs::read(&file).unwrap(), before);
    }
    assert_eq!(fs::read(&f.file).unwrap(), listed);
}
#[test]
fn a_bad_shipmaster_home_is_refused_before_the_list() {
    let f = F::new("bad-home");
    let file = f.install();
    let installed = fs::read(&file).unwrap();
    let before = fs::read(&f.file).unwrap();
    fs::create_dir_all(f.c.project.join("relative/queue")).unwrap();
    for value in ["", "relative", "./relative"] {
        for j in [false, true] {
            let mut cmd = f.command("p1", "901", j);
            cmd.env("SHIPMASTER_HOME", value);
            refusal(
                run(cmd),
                "installation_home_invalid",
                json!({"path":value}),
                &format!("SHIPMASTER_HOME is \"{value}\", not an absolute path"),
                "shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong",
                "set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line",
                j,
            );
            let mut cmd = f.command("p1", "901", j);
            cmd.env("SHIPMASTER_HOME", value).arg("extra");
            usage(run(cmd), j);
            let mut cmd = f.command("p1", "901", j);
            cmd.env("SHIPMASTER_HOME", value)
                .env("SHIPMASTER_SESSION", "");
            session(run(cmd), j);
        }
    }
    let link = f.c.root.join("data-link");
    symlink(f.c.root.join("data home"), &link).unwrap();
    for j in [false, true] {
        let mut cmd = f.command("p1", "901", j);
        cmd.env("SHIPMASTER_HOME", format!("{}//./", link.display()));
        refusal(
            run(cmd),
            "installation_home_invalid",
            json!({"path":link}),
            &format!(
                "the installation queue {} cannot be used",
                link.join("queue/queue.toml").display()
            ),
            &format!("{} is a symlink", link.display()),
            "fix what the Why line says, or set SHIPMASTER_HOME to another folder; or give the queue file's path on the command line",
            j,
        );
    }
    assert_eq!(fs::read(&f.file).unwrap(), before);
    assert_eq!(fs::read(&file).unwrap(), installed);
    assert!(!f.folder().exists());
    assert_eq!(
        files(&f.c.root.join("data home")),
        [PathBuf::from("queue/queue.toml")]
    );
    assert!(files(&f.c.project.join("relative")).is_empty());
}
