//! Item 164: old queue files stop at the import boundary, including reads.
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::io::Write;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!("CARGO_BIN_EXE_shipmaster");
const AT: &str = "2026-12-25T10:00:00.000Z";
struct Fixture {
    c: Case,
    file: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let c = Case::new("164-imported");
        c.init();
        c.write(".shipcraft.toml", include_str!("fixtures/shipcraft.toml"));
        c.write(
            "docs/items/item-901-w.md",
            "# Item 901: w\n\nLane: mechanical\nArea: a\n",
        );
        c.git(&["add", "--all"]);
        c.git(&["commit", "-m", "baseline"]);
        let anchor = c.git(&["rev-parse", "HEAD"]);
        c.write("docs/items/item-901-w.md", &format!("# Item 901: w\n\nLane: mechanical\nArea: a\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: {anchor}\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n"));
        c.git(&["add", "--all"]);
        c.git(&["commit", "-m", "card"]);
        fs::create_dir(c.root.join("queues")).unwrap();
        fs::create_dir(c.root.join("tmp")).unwrap();
        let f = Self {
            file: c.root.join("queues/old q's.toml"),
            c,
        };
        fs::write(&f.file, f.queue()).unwrap();
        for tool in ["gh", "shipcraft", "codex", "claude"] {
            f.script(
                tool,
                &format!(
                    "printf '%s\\n' '{tool}' >> {}\nexit 97",
                    quote(&f.c.root.join("calls"))
                ),
            );
        }
        f.script("git", &format!("exec {} \"$@\"", quote(&f.c.git_program)));
        let warm =
            f.c.clean_command(&f.c.git_program, &f.c.project)
                .env("TMPDIR", f.c.root.join("tmp"))
                .arg("--version")
                .output()
                .unwrap();
        assert!(warm.status.success());
        f
    }
    fn queue(&self) -> String {
        format!(
            "[projects.p1]\npath = {}\ncard_gate = false\n[queue]\nnow = [\"p1 901\"]\nnext = []\n",
            json!(self.c.project)
        )
    }
    fn folder(&self) -> PathBuf {
        PathBuf::from(format!("{}.orq", self.file.display()))
    }
    fn moved(&self) -> PathBuf {
        PathBuf::from(format!("{}.orq.imported", self.file.display()))
    }
    fn to(&self) -> PathBuf {
        self.c.root.join("shipmaster-home/queue/queue.toml")
    }
    fn line(&self) -> String {
        format!("{}\n", json!({"v":1,"imported_to":self.to(),"at":AT}))
    }
    fn mark(&self, finished: bool) {
        if finished {
            self.install();
            fs::write(self.folder(), self.line()).unwrap();
        } else {
            fs::create_dir_all(self.folder()).unwrap();
            fs::write(self.folder().join("imported"), self.line()).unwrap();
        }
    }
    fn install(&self) {
        fs::create_dir_all(self.to().parent().unwrap()).unwrap();
        fs::write(self.to(), self.queue()).unwrap();
    }
    fn list(&self) {
        fs::create_dir_all(self.c.home.join(".shipmaster")).unwrap();
        fs::write(
            self.c.home.join(".shipmaster/queues"),
            format!("{}\n", self.file.display()),
        )
        .unwrap();
    }
    fn script(&self, name: &str, body: &str) {
        let p = self.c.root.join("bin").join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = self.c.clean_command(Path::new(BIN), &self.c.project);
        c.args(args)
            .env("PATH", self.c.child_path())
            .env("TMPDIR", self.c.root.join("tmp"))
            .env("LC_ALL", "C")
            .env("SHIPMASTER_POLL_MS", "250");
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        finish(
            self.command(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }
    fn args(&self) -> Vec<Vec<String>> {
        let q = self.file.to_str().unwrap();
        vec![
            vec!["status", q],
            vec!["pending", q],
            vec!["wait", q, "p1", "901"],
            vec!["watch", q, "p1", "901"],
            vec!["answer", q, "p1/901/no_rows", "retry"],
            vec!["close", q, "p1", "901", "--pr=13"],
            vec!["queue", q, "--once"],
            vec!["start", q],
        ]
        .into_iter()
        .map(|a| a.into_iter().map(str::to_owned).collect())
        .chain([vec![
            "run".into(),
            self.c.project.display().to_string(),
            "901".into(),
            format!("--queue={q}"),
        ]])
        .collect()
    }
    fn expected(&self, finished: bool) -> String {
        if finished {
            format!(
                "shipmaster refused: queue file {} was imported into the installation queue\nWhy: its entries and its state moved to {}, and {} stays as it was, so a read of it would show a stopped copy and a write to it would be lost\nNext: run the command again without the file, which uses the installation queue; for shipmaster run, give --queue with no value\n",
                self.file.display(),
                self.to().display(),
                self.file.display()
            )
        } else {
            format!(
                "shipmaster refused: queue file {} is being imported into the installation queue\nWhy: shipmaster queue import began on it and has not ended, so nothing may read or write its state meanwhile\nNext: wait for that import to end; if none runs, finish it with shipmaster queue import {}\n",
                self.file.display(),
                quote(&self.file)
            )
        }
    }
    fn refusal(&self, out: &Output, finished: bool) {
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), self.expected(finished));
    }
    fn json_refusal(&self, out: &Output, known: bool) {
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["schema"], "shipmaster-error");
        assert_eq!(v["version"], 1);
        assert_eq!(v["code"], "queue_file_imported");
        let mut args = json!({"file":self.file});
        if known {
            args["imported_to"] = json!(self.to());
        }
        assert_eq!(v["args"], args);
    }
    fn journal(&self) -> PathBuf {
        self.c.project.join(".git/orq/journal.jsonl")
    }
    fn refused_attempt(&self) {
        fs::create_dir_all(self.journal().parent().unwrap()).unwrap();
        let start = json!({"v":1,"kind":"start","item":"901","phase":"red","attempt":1,"agent":"codex","model":null,"effort":null,"at":"2026-01-05T10:00:00.000Z","pack":"none","red_commit":null,"lock":null});
        let end = json!({"v":1,"kind":"end","item":"901","phase":"red","attempt":1,"at":"2026-01-05T10:05:00.000Z","result":"refused","exit":null,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null});
        fs::write(self.journal(), format!("{start}\n{end}\n")).unwrap();
    }
    fn item_lock(&self) -> File {
        let path = self.folder().join("items/p1-901.lock");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("{}\n", json!({"v":1,"pid":std::process::id(),"project":"p1","id":"901","areas":"*","since":AT}))).unwrap();
        hold(&path)
    }
    fn race(&self, moved: bool) {
        fs::create_dir_all(self.folder()).unwrap();
        let action = if moved {
            format!(
                "/bin/mv {} {}\nprintf '%s\\n' {} > {}",
                quote(&self.folder()),
                quote(&self.moved()),
                shell(self.line().trim_end()),
                quote(&self.folder())
            )
        } else {
            String::new()
        };
        self.script(
            "git",
            &format!(
                "if [ ! -e {} ] && [ ! -e {} ]; then\nprintf '%s\\n' {} > {}\n{action}\nfi\nexec {} \"$@\"",
                quote(&self.moved().join("imported")),
                quote(&self.folder().join("imported")),
                shell(self.line().trim_end()),
                quote(&self.folder().join("imported")),
                quote(&self.c.git_program)
            ),
        );
    }
}
fn shell(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn hold(path: &Path) -> File {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    f.try_lock().unwrap();
    f
}
fn finish(mut child: Child) -> Output {
    let deadline = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!(
                "command did not end: {:?}",
                child.wait_with_output().unwrap()
            );
        }
        thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}
type Tree = BTreeMap<PathBuf, (u32, Vec<u8>)>;
fn snapshot(root: &Path) -> Tree {
    fn walk(root: &Path, p: &Path, out: &mut Tree) {
        let m = fs::symlink_metadata(p).unwrap();
        let bytes = if m.file_type().is_symlink() {
            fs::read_link(p)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec()
        } else if m.is_file() {
            fs::read(p).unwrap()
        } else {
            vec![]
        };
        out.insert(
            p.strip_prefix(root).unwrap().to_path_buf(),
            (m.permissions().mode(), bytes),
        );
        if m.is_dir() {
            for e in fs::read_dir(p).unwrap() {
                walk(root, &e.unwrap().path(), out);
            }
        }
    }
    let mut out = Tree::new();
    walk(root, root, &mut out);
    out
}
#[test]
fn every_command_refuses_a_file_whose_import_ended() {
    let f = Fixture::new();
    f.mark(true);
    let before = snapshot(&f.c.root);
    for args in f.args() {
        f.refusal(
            &f.run(&args.iter().map(String::as_str).collect::<Vec<_>>()),
            true,
        );
        assert_eq!(snapshot(&f.c.root), before, "{args:?}");
    }
    let link = f.file.parent().unwrap().join("link.toml");
    symlink(&f.file, &link).unwrap();
    let before = snapshot(&f.c.root);
    f.refusal(&f.run(&["status", link.to_str().unwrap()]), true);
    assert_eq!(snapshot(&f.c.root), before);
}
#[test]
fn every_command_refuses_a_file_whose_import_did_not_end() {
    let f = Fixture::new();
    f.mark(false);
    let before = snapshot(&f.c.root);
    for args in f.args() {
        f.refusal(
            &f.run(&args.iter().map(String::as_str).collect::<Vec<_>>()),
            false,
        );
        assert_eq!(snapshot(&f.c.root), before, "{args:?}");
    }
    f.refusal(
        &f.run(&[
            "close",
            f.file.to_str().unwrap(),
            "unknown",
            "901",
            "--pr=13",
        ]),
        false,
    );
    fs::write(&f.file, "not valid TOML").unwrap();
    let out = f.run(&["status", f.file.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["code"], "queue_file_invalid");
}
#[test]
fn the_error_document_names_the_installation_queue() {
    for finished in [true, false] {
        let f = Fixture::new();
        f.mark(finished);
        if !finished {
            fs::write(f.folder().join("imported"), "{\"v\":").unwrap();
        }
        for mut args in f
            .args()
            .into_iter()
            .filter(|a| ["status", "pending", "watch", "answer"].contains(&a[0].as_str()))
        {
            args.push("--json".into());
            f.json_refusal(
                &f.run(&args.iter().map(String::as_str).collect::<Vec<_>>()),
                finished,
            );
        }
    }
}
#[test]
fn an_import_that_begins_after_the_first_look_stops_the_write() {
    for moved in [false, true] {
        for command in ["answer", "answer-note", "close", "run", "run-held", "ready"] {
            if moved && matches!(command, "close" | "answer-note" | "run-held") {
                continue;
            }
            let f = Fixture::new();
            f.list();
            if command == "ready" {
                fs::write(
                    &f.file,
                    f.queue().replace(
                        "now = [\"p1 901\"]\nnext = []",
                        "now = []\nnext = [\"p1 901\"]",
                    ),
                )
                .unwrap();
            }
            if command.starts_with("answer") || command == "close" {
                f.refused_attempt();
            }
            let journal = fs::read(f.journal()).ok();
            let queue = fs::read(&f.file).unwrap();
            let held = if command == "run-held" {
                Some(f.item_lock())
            } else {
                None
            };
            f.race(moved);
            let q = f.file.to_str().unwrap();
            let flag = format!("--queue={q}");
            let args = match command {
                "answer" => vec!["answer", q, "p1/901/refused/red-1", "retry"],
                "answer-note" => vec!["answer", q, "p1/901/refused/red-1", "retry", "--note"],
                "close" => vec!["close", q, "p1", "901", "--pr=13"],
                "ready" => vec!["item", "ready", "p1", "901"],
                _ => vec!["run", f.c.project.to_str().unwrap(), "901", &flag],
            };
            let out = if command == "answer-note" {
                let mut child = f
                    .command(&args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(b"try again\n")
                    .unwrap();
                finish(child)
            } else {
                f.run(&args)
            };
            f.refusal(&out, false);
            assert_eq!(fs::read(&f.file).unwrap(), queue);
            assert_eq!(fs::read(f.journal()).ok(), journal);
            assert!(!f.c.root.join("calls").exists());
            for folder in [f.folder(), f.moved()] {
                for name in ["session-1.lock", "runner-1.lock"] {
                    assert!(!folder.join(name).exists(), "took a slot before refusing");
                }
            }
            if moved {
                assert_eq!(fs::read_to_string(f.folder()).unwrap(), f.line());
            }
            let answers = if moved { f.moved() } else { f.folder() }.join("answers.jsonl");
            if answers.exists() {
                assert!(fs::read(answers).unwrap().is_empty());
            }
            drop(held);
            let item = if moved { f.moved() } else { f.folder() }.join("items/p1-901.lock");
            if item.exists() {
                drop(hold(&item));
            }
            assert!(f.c.git(&["branch", "--list", "item/*"]).is_empty());
        }
    }
    for command in ["watch", "wait"] {
        let f = Fixture::new();
        let held = f.item_lock();
        let mut cmd = f.command(&[command, f.file.to_str().unwrap(), "p1", "901"]);
        if command == "watch" {
            cmd.arg("--follow");
            let events = f.folder().join("events/p1-901");
            fs::create_dir_all(&events).unwrap();
            fs::write(events.join("1-red.jsonl"), format!("{}\n", json!({"seq":1,"at":AT,"role":"red","agent":"codex","model":"gpt-6.1-sol","kind":"message","summary":"first read","text":"first read","truncated":false}))).unwrap();
        }
        // Watch emits an event; wait is silent, so observe its first read through git.
        let seen = f.c.root.join("read-seen");
        f.script(
            "git",
            &format!(
                "/usr/bin/touch {}\nexec {} \"$@\"",
                quote(&seen),
                quote(&f.c.git_program)
            ),
        );
        let output = f.c.root.join("first-read");
        let reader = File::create(&output).unwrap();
        let mut child = cmd.stdout(reader).stderr(Stdio::piped()).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while if command == "watch" {
            fs::metadata(&output).unwrap().len() == 0
        } else {
            !seen.exists()
        } {
            if child.try_wait().unwrap().is_some() {
                panic!(
                    "ended before its first read: {:?}",
                    child.wait_with_output().unwrap()
                );
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                panic!("no first read: {:?}", child.wait_with_output().unwrap());
            }
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(300));
        f.mark(false);
        let out = finish(child);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(
            text(&out.stderr).contains(f.expected(false).trim_end()),
            "{out:?}"
        );
        drop(held);
    }
}
#[test]
fn a_listed_file_that_was_imported_is_refused_and_says_how_to_finish() {
    let f = Fixture::new();
    f.list();
    f.mark(false);
    for args in [vec!["status"], vec!["item", "ready", "p1", "901"]] {
        f.refusal(&f.run(&args), false);
    }
    f.json_refusal(&f.run(&["item", "ready", "p1", "901", "--json"]), true);
    f.install();
    let out = f.run(&["status", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty());
    assert!(text(&out.stdout).contains(f.to().to_str().unwrap()));
}
#[test]
fn the_installation_queue_takes_a_project_whose_lock_names_the_imported_file() {
    let f = Fixture::new();
    f.mark(true);
    let lock = f.c.project.join(".git/orq/queue-project.lock");
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    fs::write(
        &lock,
        format!(
            "{}\n",
            json!({"v":1,"file":f.file,"project":"p1","pid":77,"since":AT})
        ),
    )
    .unwrap();
    let out = f.run(&["status"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(text(&out.stdout).contains("can start"), "{out:?}");
    let out = f.run(&["queue", "--once"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(text(&out.stdout).contains("started p1 901"), "{out:?}");
}
