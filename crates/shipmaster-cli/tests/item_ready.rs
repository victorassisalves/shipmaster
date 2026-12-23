//! Item 106: a person moves a ready card through the public command line.
#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    fs::{self, File},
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
const USAGE: &str = "shipmaster: usage: shipmaster item ready <project> <id> [--json]";
const GIVE: &str = "; or give shipmaster an installation queue: shipmaster queue import moves a listed queue file there, and shipmaster project add <path> adds a project to it";
const SESSION_WHY: &str = "SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person";
const SESSION_NEXT: &str = "run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item ready again";
struct F {
    c: Case,
    file: PathBuf,
}
impl F {
    fn new(name: &str) -> Self {
        let c = Case::new(&format!("106-{name}"));
        c.init();
        c.write("code.rs", "base\n");
        c.git(&["add", "."]);
        c.git(&["commit", "-m", "code"]);
        let anchor = c.git(&["rev-parse", "HEAD"]);
        for id in ["901", "902", "903", "904"] {
            c.write(&format!("docs/items/item-{id}-w.md"), &format!("# Item {id}: A person reads the card\n\nLane: behavior\nArea: a{id}\n\n## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n- Process: one commit.\n- Source: Board | https://example.invalid/b/1\n\n## Choices\n1. One reader.\n\n## Frozen interface\nfn run();\n\n## Acceptance criteria\n1. Ordinary.\n2. Boundary.\n\n## Pre-RED gate\n- Anchor: {anchor}\n- Result: passed\n- Cases: 12\n- Product lines: 400\n- Adversarial check: a317792\n"));
        }
        c.git(&["add", "."]);
        c.git(&["commit", "-m", "cards"]);
        for tool in ["git", "shipcraft", "gh", "codex", "claude"] {
            let body = if tool == "git" {
                format!("exec {} \"$@\"", quote(&c.git_program))
            } else {
                format!(
                    "printf '%s\\n' '{tool}' >> {}\nexit 97",
                    quote(&c.root.join("ran"))
                )
            };
            let p = c.root.join("bin").join(tool);
            fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::create_dir(c.root.join("other")).unwrap();
        let file = c.root.join("my queues/q.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let f = Self { c, file };
        f.write("now = [\"p1 900\"]\nnext = [\"p1 901\"]\n");
        f.list(&format!("{}\n", f.file.display()));
        f
    }
    fn header(&self) -> String {
        format!("[projects.p1]\npath = {}\n[queue]\n", json!(self.c.project))
    }
    fn write(&self, lists: &str) {
        fs::write(&self.file, self.header() + lists).unwrap();
    }
    fn bytes(&self) -> Vec<u8> {
        fs::read(&self.file).unwrap()
    }
    fn list(&self, lines: &str) {
        fs::create_dir_all(self.c.home.join(".shipmaster")).unwrap();
        fs::write(self.c.home.join(".shipmaster/queues"), lines).unwrap();
    }
    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = self.c.clean_command(Path::new(BIN), cwd);
        cmd.env("PATH", self.c.root.join("bin")).args(args);
        cmd
    }
    fn ready(&self, project: &str, id: &str, j: bool) -> Command {
        let mut cmd = self.command(&self.c.project, &["item", "ready", project, id]);
        if j {
            cmd.arg("--json");
        }
        cmd
    }
    fn run(&self, project: &str, id: &str, j: bool) -> Output {
        run(self.ready(project, id, j))
    }
    fn json(&self, id: &str) -> Value {
        document(self.run("p1", id, true))
    }
    fn folder(&self) -> PathBuf {
        PathBuf::from(format!("{}.orq", self.file.display()))
    }
    fn data(&self) -> PathBuf {
        self.c.root.join("data home")
    }
    fn installation(&self) -> PathBuf {
        self.data().join("queue/queue.toml")
    }
    fn install(&self, lists: &str) {
        fs::create_dir_all(self.installation().parent().unwrap()).unwrap();
        fs::write(self.installation(), self.header() + lists).unwrap();
    }
    fn installed(&self, cwd: &Path, project: &str, id: &str, j: bool) -> Command {
        let mut cmd = self.command(cwd, &["item", "ready", project, id]);
        cmd.env("SHIPMASTER_HOME", self.data());
        if j {
            cmd.arg("--json");
        }
        cmd
    }
}
impl Drop for F {
    fn drop(&mut self) {
        assert!(!self.c.root.join("ran").exists(), "an external tool ran");
    }
}
fn run(mut cmd: Command) -> Output {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            panic!("command blocked: {:?}", child.wait_with_output().unwrap());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn success(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn document(out: Output) -> Value {
    success(&out);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn refusal(out: Output, code: &str, args: Value, fields: [&str; 3], j: bool) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let [what, why, next] = fields;
    let body = format!("shipmaster refused: {what}\nWhy: {why}\nNext: {next}");
    if j {
        assert!(out.stderr.is_empty(), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"args":args,"by":json_name!(),"code":code,"command":"item ready","lines":body.lines().collect::<Vec<_>>(),"next":next,"schema":concat!(json_name!(), "-error"),"text":body,"version":1,"what":what,"why":why})
        );
        assert_eq!(
            text(&out.stdout),
            format!("{}\n", serde_json::to_string_pretty(&v).unwrap())
        );
    } else {
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(text(&out.stderr), format!("{body}\n"));
    }
}
fn error(out: Output, code: &str, args: Value) -> Value {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema"], "shipmaster-error");
    assert_eq!(v["command"], "item ready");
    assert_eq!(v["code"], code);
    assert_eq!(v["args"], args);
    v
}
fn usage(out: Output, j: bool) {
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    if j {
        assert!(out.stderr.is_empty());
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"schema":"shipmaster-error","version":1,"command":"item ready","code":"usage","by":"shipmaster","args":{},"what":"shipmaster item ready <project> <id> [--json]","why":"","next":"","text":USAGE,"lines":[USAGE]})
        );
    } else {
        assert!(out.stdout.is_empty());
        assert_eq!(text(&out.stderr), format!("{USAGE}\n"));
    }
}
fn first(file: &Path, id: &str, from: Option<&str>, n: usize) -> String {
    match from {
        Some("now") => format!(
            "shipmaster item ready: \"p1 {id}\" is already entry {n} of now in {}; nothing changed",
            file.display()
        ),
        Some(list) => format!(
            "shipmaster item ready: moved \"p1 {id}\" from {list} to the end of now in {}; it is entry {n} of now",
            file.display()
        ),
        None => format!(
            "shipmaster item ready: added \"p1 {id}\", which was in no list, to the end of now in {}; it is entry {n} of now",
            file.display()
        ),
    }
}
fn next(file: &Path, running: bool, installed: bool) -> String {
    if running {
        let status = if installed {
            "shipmaster status".into()
        } else {
            format!("shipmaster status {}", quote(file))
        };
        format!(
            "Next: a shipmaster queue runs on {} and reads it at its next plan, unless it plans no more (it runs with --once, or it stopped starting items); {status} shows whether the entry has started",
            file.display()
        )
    } else {
        let start = if installed {
            "shipmaster start".into()
        } else {
            format!("shipmaster start {}", quote(file))
        };
        format!(
            "Next: no shipmaster queue runs on {}; run {start} to start it",
            file.display()
        )
    }
}
fn text_success(
    out: Output,
    file: &Path,
    id: &str,
    from: Option<&str>,
    n: usize,
    running: bool,
    installed: bool,
) {
    success(&out);
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}\n{}\n",
            first(file, id, from, n),
            next(file, running, installed)
        )
    );
}
fn moved(
    v: &Value,
    file: &Path,
    id: &str,
    from: Option<&str>,
    n: usize,
    running: bool,
    installed: bool,
) {
    let command = if running {
        if installed {
            "shipmaster status".into()
        } else {
            format!("shipmaster status {}", quote(file))
        }
    } else if installed {
        "shipmaster start".into()
    } else {
        format!("shipmaster start {}", quote(file))
    };
    assert_eq!(
        *v,
        json!({"schema":"shipmaster-item-ready","version":1,"file":file,"project":"p1","item":id,"from":from,"changed":from != Some("now"),"position":n,"queue_runs":running,"next_command":command,"text":first(file,id,from,n)})
    );
}
fn hold(path: &Path) -> File {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    file.try_lock().unwrap();
    file
}
fn files(root: &Path) -> Vec<PathBuf> {
    fn visit(root: &Path, p: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(p).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                visit(root, &entry.path(), out);
            } else {
                out.push(entry.path().strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &mut out);
    out.sort();
    out
}
#[test]
fn the_json_document_matches_its_golden_file() {
    let f = F::new("golden");
    let out = f.run("p1", "901", true);
    success(&out);
    assert_eq!(
        text(&out.stdout).replace(f.c.root.to_str().unwrap(), "<root>"),
        include_str!("fixtures/json-v1/shipmaster-item-ready.json")
    );
}
#[test]
fn a_ready_card_moves_from_next_or_later_to_the_end_of_now() {
    let f = F::new("move");
    let other = f.c.root.join("q-project");
    fs::create_dir(&other).unwrap();
    let header = format!("[projects.q]\npath = {}\n{}", json!(other), f.header());
    let before = "now = [ # now\n  \"p1 900\", # old\n]\nnext = [\n  \"p1 901\", # first\n  \"p1 902\", # second\n]\nlater = [\n  \"p1 903\", # third\n  \"q 904\", # other project\n]\n# tail\n";
    fs::write(&f.file, header.clone() + before).unwrap();
    text_success(
        f.run("p1", "901", false),
        &f.file,
        "901",
        Some("next"),
        2,
        false,
        false,
    );
    let after1 = before
        .replace(
            "  \"p1 900\", # old\n",
            "  \"p1 900\", # old\n  \"p1 901\", # first\n",
        )
        .replace("next = [\n  \"p1 901\", # first\n", "next = [\n");
    assert_eq!(text(&f.bytes()), header.clone() + &after1);
    moved(
        &f.json("903"),
        &f.file,
        "903",
        Some("later"),
        3,
        false,
        false,
    );
    let after2 = after1
        .replace(
            "  \"p1 901\", # first\n",
            "  \"p1 901\", # first\n  \"p1 903\", # third\n",
        )
        .replace("later = [\n  \"p1 903\", # third\n", "later = [\n");
    assert_eq!(text(&f.bytes()), header.clone() + &after2);
    moved(&f.json("904"), &f.file, "904", None, 4, false, false);
    let after3 = after2.replace(
        "  \"p1 903\", # third\n",
        "  \"p1 903\", # third\n  \"p1 904\",\n",
    );
    assert_eq!(text(&f.bytes()), header + &after3);
}
#[test]
fn an_entry_already_in_now_stays_and_nothing_changes() {
    let f = F::new("unchanged");
    for entry in ["\"p1  902\"", "\"p1 901\""] {
        let id = if entry.contains("902") { "902" } else { "901" };
        f.write(&format!("now = [\"p1 900\", {entry}]\nnext = []\n"));
        let bytes = f.bytes();
        let ino = fs::metadata(&f.file).unwrap().ino();
        for _ in 0..2 {
            text_success(
                f.run("p1", id, false),
                &f.file,
                id,
                Some("now"),
                2,
                false,
                false,
            );
            moved(&f.json(id), &f.file, id, Some("now"), 2, false, false);
            assert_eq!(f.bytes(), bytes);
            assert_eq!(fs::metadata(&f.file).unwrap().ino(), ino);
        }
        assert_eq!(files(&f.folder()), [PathBuf::from("queue-edit.lock")]);
    }
}
#[test]
fn a_card_that_cannot_be_marked_is_refused_and_nothing_is_written() {
    for row in 0..4 {
        let f = F::new(&format!("blocked-{row}"));
        let card = f.c.project.join("docs/items/item-901-w.md");
        let (codes, why) = match row {
            0 => {
                fs::write(&card, "# Item 901: A person reads the card\n").unwrap();
                f.c.git(&["add", "."]);
                f.c.git(&["commit", "-m", "gaps"]);
                ("not_ready", "the card has 13 gaps".to_owned())
            }
            1 => {
                let s = fs::read_to_string(&card).unwrap();
                let s = s
                    .lines()
                    .map(|l| {
                        if l.starts_with("- Anchor:") {
                            "- Anchor: deadbee"
                        } else {
                            l
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
                fs::write(&card, s).unwrap();
                ("differs_from_main, anchor_not_on_main", "docs/items/item-901-w.md differs from the file on main; pull main first, then land this file by a PR or take the file from main, and check again; the anchor deadbee is not a commit on main; pull main first, and if it is still not there, run the pre-RED gate again from main".into())
            }
            2 => {
                f.c.git(&["branch", "item/901-w"]);
                (
                    "item_started",
                    "item 901 has started: branch item/901-w exists".into(),
                )
            }
            _ => {
                f.write("now = [\"p1 901\"]\nnext = []\n");
                f.c.write(".git/orq/journal.jsonl", &format!("{}\n", json!({"v":1,"kind":"merged","item":"901","at":"2026-12-10T11:00:00.000Z","pr":7,"head":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","merge_commit":"cccccccccccccccccccccccccccccccccccccccc","branch":"item/901-w","lock":null})));
                (
                    "item_finished",
                    "item 901 is done: the journal has its merge".into(),
                )
            }
        };
        let bytes = f.bytes();
        for j in [false, true] {
            blocked(&f, f.run("p1", "901", j), &f.file, codes, &why, false, j);
        }
        assert_eq!(f.bytes(), bytes);
        assert!(!f.folder().exists());
    }
    let f = F::new("item-lock");
    let bytes = f.bytes();
    let held = hold(&f.folder().join("items/p1-901.lock"));
    for j in [false, true] {
        blocked(
            &f,
            f.run("p1", "901", j),
            &f.file,
            "item_started",
            "item 901 has started: a shipmaster queue holds its item lock",
            false,
            j,
        );
    }
    assert_eq!(f.bytes(), bytes);
    drop(held);
    moved(
        &f.json("901"),
        &f.file,
        "901",
        Some("next"),
        2,
        false,
        false,
    );
}
fn blocked(f: &F, out: Output, file: &Path, codes: &str, why: &str, installed: bool, j: bool) {
    let status = if installed {
        "shipmaster status".into()
    } else {
        format!("shipmaster status {}", quote(file))
    };
    refusal(
        out,
        "item_not_ready",
        json!({"file":file,"project":"p1","item":"901","blocked_by":codes}),
        [
            &format!("item 901 of project p1 cannot be marked ready: {codes}"),
            why,
            &format!(
                "run shipmaster item check {} 901 and {status} to see what blocks it, fix that, then run shipmaster item ready p1 901 again",
                quote(&f.c.project)
            ),
        ],
        j,
    );
}
#[test]
fn it_finds_the_queue_file_as_wait_does() {
    let f = F::new("find");
    let bytes = f.bytes();
    let list = f.c.home.join(".shipmaster/queues");
    fs::remove_file(&list).unwrap();
    for lines in [None, Some(""), Some("\n")] {
        if let Some(s) = lines {
            f.list(s);
        }
        for j in [false, true] {
            refusal(
                f.run("p1", "901", j),
                "queue_file_not_listed",
                json!({}),
                [
                    &format!(
                        "shipmaster item ready finds no installation queue and no queue file in {}",
                        list.display()
                    ),
                    &format!(
                        "it uses the installation queue, {}, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither",
                        f.c.root.join("shipmaster-home/queue/queue.toml").display()
                    ),
                    &format!(
                        "run shipmaster start <file> once with the queue file's path, which adds it to the list and starts its items, then run shipmaster item ready again from the project's folder{GIVE}"
                    ),
                ],
                j,
            );
        }
    }
    let mut cmd = f.ready("p1", "901", true);
    cmd.env_remove("HOME").env_remove("SHIPMASTER_HOME");
    let v = error(run(cmd), "queue_file_not_listed", json!({}));
    assert_eq!(
        v["what"],
        "shipmaster item ready finds no installation queue and no queue file in $HOME/.shipmaster/queues"
    );
    assert_eq!(
        v["why"],
        "it uses the installation queue, queue/queue.toml in shipmaster's data folder, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither"
    );
    f.list(&format!("{}\n", f.file.display()));
    let v = error(
        run(f.command(&f.c.home, &["item", "ready", "p1", "901", "--json"])),
        "queue_file_not_listed",
        json!({}),
    );
    assert_eq!(
        v["next"],
        format!(
            "run shipmaster item ready from the folder of a project the queue file names; if the list does not have the file, shipmaster start <file> adds it, and also starts its items{GIVE}"
        )
    );
    let second = f.c.root.join("second.toml");
    fs::write(&second, &bytes).unwrap();
    f.list(&format!("{}\n{}\n", f.file.display(), second.display()));
    let v = error(f.run("p1", "901", true), "queue_file_not_listed", json!({}));
    assert_eq!(
        v["next"],
        format!(
            "remove every line that leads to the old one from the list, then run shipmaster item ready again{GIVE}"
        )
    );
    let home_file = f.c.root.join("home-project.toml");
    let home_bytes = format!(
        "[projects.h]\npath = {}\n[queue]\nnow = []\n",
        json!(f.c.home)
    );
    fs::write(&home_file, &home_bytes).unwrap();
    f.list(&format!("{}\n", home_file.display()));
    error(
        run(f.command(&f.c.home, &["item", "ready", "h", "901", "--json"])),
        "queue_file_not_listed",
        json!({}),
    );
    assert_eq!(fs::read_to_string(&home_file).unwrap(), home_bytes);
    assert_eq!(f.bytes(), bytes);
    let link = f.c.root.join("link.toml");
    symlink(&f.file, &link).unwrap();
    f.list(&format!("{}\n", link.display()));
    text_success(
        run(f.command(
            &f.c.project.join("docs/items"),
            &["item", "ready", "p1", "901"],
        )),
        &f.file,
        "901",
        Some("next"),
        2,
        false,
        false,
    );
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
}
#[test]
fn a_project_or_file_it_cannot_use_is_refused() {
    let f = F::new("unusable");
    let bytes = f.bytes();
    for j in [false, true] {
        unknown(f.run("p2", "901", j), &f.file, j);
    }
    assert_eq!(f.bytes(), bytes);
    let v = error(
        f.run("p1", "999", true),
        "item_file_missing",
        json!({"path":f.c.project,"item":"999"}),
    );
    assert_eq!(
        v["what"],
        format!("item 999 has no item file in {}", f.c.project.display())
    );
    assert_eq!(f.bytes(), bytes);
    for (lists, reason) in [
        (
            "next = [\"p1 901\"]\n",
            "it has no now list; add now = [] to its [queue] table",
        ),
        (
            "now = []\nnext = [\n\"p1 901\"\n, \"p1 902\"\n]\n",
            "the edited file failed the check in memory: not TOML: invalid array expected `]`",
        ),
    ] {
        f.write(lists);
        let bytes = f.bytes();
        for j in [false, true] {
            write_failed(f.run("p1", "901", j), &f.file, reason, j);
        }
        assert_eq!(f.bytes(), bytes);
    }
    f.write("now = [\"p1 901\"]\nnext = [\"p1 901\"]\n");
    let bytes = f.bytes();
    let v = error(f.run("p1", "901", true), "queue_file_not_listed", json!({}));
    assert!(
        v["why"]
            .as_str()
            .unwrap()
            .ends_with("queue.next entry `p1 901` repeats `p1 901` of queue.now")
    );
    assert_eq!(f.bytes(), bytes);
}
fn unknown(out: Output, file: &Path, j: bool) {
    refusal(
        out,
        "queue_project_unknown",
        json!({"file":file,"project":"p2"}),
        [
            &format!("project p2 is not in queue file {}", file.display()),
            "shipmaster item ready moves an entry of a project the queue file names, and it names p1",
            "name one of its projects, or add [projects.p2] to the queue file",
        ],
        j,
    );
}
fn write_failed(out: Output, file: &Path, reason: &str, j: bool) {
    refusal(
        out,
        "queue_write_failed",
        json!({"file":file}),
        [
            &format!(
                "shipmaster item ready cannot write queue file {}",
                file.display()
            ),
            reason,
            "fix what the Why line says, then run shipmaster item ready again; the queue file is as it was",
        ],
        j,
    );
}
#[test]
fn a_call_in_another_form_gets_the_usage_line() {
    let f = F::new("usage");
    let bytes = f.bytes();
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
            let mut cmd = f.command(&f.c.project, &args);
            if j {
                cmd.arg("--json");
            }
            usage(run(cmd), j);
        }
    }
    for j in [false, true] {
        let mut cmd = f.command(&f.c.project, &["item", "ready"]);
        cmd.arg(OsStr::from_bytes(b"p\xff")).arg("901");
        if j {
            cmd.arg("--json");
        }
        refusal(
            run(cmd),
            "argument_not_utf8",
            json!({"argument":"p�"}),
            [
                "argument p� is not UTF-8",
                "shipmaster reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8",
                "give that argument in UTF-8 (rename the file or folder if its name is not), then run shipmaster again",
            ],
            j,
        );
        let mut cmd = f.ready("p1", "901", j);
        cmd.arg(OsStr::from_bytes(b"-\xff"));
        usage(run(cmd), j);
    }
    assert_eq!(f.bytes(), bytes);
    assert!(!f.folder().exists());
}
#[test]
fn inside_an_agent_session_it_refuses_before_it_reads() {
    let f = F::new("session");
    let bytes = f.bytes();
    for key in ["SHIPMASTER_SESSION", "ORQ_SESSION"] {
        for value in ["1", ""] {
            for (project, id) in [("p1", "901"), ("absent", "999")] {
                for j in [false, true] {
                    let mut cmd = f.ready(project, id, j);
                    cmd.env(key, value);
                    refusal(
                        run(cmd),
                        "item_in_agent_session",
                        json!({}),
                        [
                            "shipmaster item ready does not run inside an agent session that shipmaster started",
                            SESSION_WHY,
                            SESSION_NEXT,
                        ],
                        j,
                    );
                }
            }
        }
    }
    let mut cmd = f.command(&f.c.project, &["item", "ready"]);
    cmd.env("ORQ_SESSION", "1");
    usage(run(cmd), false);
    assert_eq!(f.bytes(), bytes);
    assert!(!f.folder().exists());
}
#[test]
fn two_calls_at_once_both_land_and_a_held_edit_lock_is_waited_for() {
    let f = F::new("concurrent");
    for _ in 0..10 {
        f.write(
            "now = []\nnext = [\n  \"p1 901\",\n  \"p1 902\",\n  \"p1 903\",\n  \"p1 904\",\n]\n",
        );
        let children: Vec<_> = ["901", "902", "903", "904"]
            .into_iter()
            .map(|id| {
                f.ready("p1", id, true)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in children {
            success(&child.wait_with_output().unwrap());
        }
        // Read through the CLI too, without depending on the order of competing writers.
        for id in ["901", "902", "903", "904"] {
            let v = f.json(id);
            assert_eq!(v["from"], "now");
            assert_eq!(v["changed"], false);
        }
        let s = String::from_utf8(f.bytes()).unwrap();
        let (now, rest) = s.split_once("next = [").unwrap();
        for id in ["901", "902", "903", "904"] {
            assert_eq!(now.matches(&format!("\"p1 {id}\"")).count(), 1);
        }
        assert_eq!(rest.trim(), "]");
    }
    f.write("now = []\nnext = [\"p1 901\"]\n");
    let held = hold(&f.folder().join("queue-edit.lock"));
    let mut child = f
        .ready("p1", "901", true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        child.try_wait().unwrap().is_none(),
        "did not wait for the edit lock"
    );
    drop(held);
    moved(
        &document(child.wait_with_output().unwrap()),
        &f.file,
        "901",
        Some("next"),
        1,
        false,
        false,
    );
}
#[test]
fn a_running_queue_keeps_its_lock_and_the_answer_says_so() {
    let f = F::new("running");
    let held = hold(&f.folder().join("queue.lock"));
    text_success(
        f.run("p1", "901", false),
        &f.file,
        "901",
        Some("next"),
        2,
        true,
        false,
    );
    moved(&f.json("902"), &f.file, "902", None, 3, true, false);
    let probe = File::options()
        .read(true)
        .write(true)
        .open(f.folder().join("queue.lock"))
        .unwrap();
    assert!(probe.try_lock().is_err());
    drop(held);
    moved(&f.json("902"), &f.file, "902", Some("now"), 3, false, false);
}
#[test]
fn the_file_keeps_its_mode_its_link_and_every_byte_outside_the_edit() {
    let f = F::new("bytes");
    let before = "# before\n[queue] # header\nnow = [ # now\n  \"p1 900\" # old\n] # end now\nnext = [ # next\n  \"p1 902\", # stays\n  \"p1 901\" # mine\n] # end next\n# tail";
    let after = "# before\n[queue] # header\nnow = [ # now\n  \"p1 900\", # old\n  \"p1 901\", # mine\n] # end now\nnext = [ # next\n  \"p1 902\", # stays\n] # end next\n# tail";
    let head = format!("[projects.p1]\npath = {}\n", json!(f.c.project));
    fs::write(
        &f.file,
        format!("\u{feff}{}", (head.clone() + before).replace('\n', "\r\n")),
    )
    .unwrap();
    fs::set_permissions(&f.file, fs::Permissions::from_mode(0o600)).unwrap();
    let link = f.file.parent().unwrap().join("link.toml");
    symlink(&f.file, &link).unwrap();
    f.list(&format!("{}\n", link.display()));
    text_success(
        f.run("p1", "901", false),
        &f.file,
        "901",
        Some("next"),
        2,
        false,
        false,
    );
    assert_eq!(
        f.bytes(),
        format!("\u{feff}{}", (head + after).replace('\n', "\r\n")).as_bytes()
    );
    assert_eq!(
        fs::metadata(&f.file).unwrap().permissions().mode() & 0o777,
        0o600
    );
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
    let listed = f.bytes();
    f.install("now = [\n  \"p1 900\",\n]\nnext = [\n  \"p1 901\", # first\n]\n");
    let file = f.installation();
    text_success(
        run(f.installed(&f.c.root.join("other"), "p1", "901", false)),
        &file,
        "901",
        Some("next"),
        2,
        false,
        true,
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        f.header() + "now = [\n  \"p1 900\",\n  \"p1 901\", # first\n]\nnext = [\n]\n"
    );
    assert_eq!(
        files(&f.data()),
        [
            PathBuf::from("queue/queue.toml"),
            PathBuf::from("queue/queue.toml.orq/queue-edit.lock")
        ]
    );
    let folder = PathBuf::from(format!("{}.orq", file.display()));
    let held = hold(&folder.join("queue.lock"));
    text_success(
        run(f.installed(&f.c.home, "p1", "902", false)),
        &file,
        "902",
        None,
        3,
        true,
        true,
    );
    moved(
        &document(run(f.installed(&f.c.project, "p1", "903", true))),
        &file,
        "903",
        None,
        4,
        true,
        true,
    );
    drop(held);
    moved(
        &document(run(f.installed(&f.c.project, "p1", "903", true))),
        &file,
        "903",
        Some("now"),
        4,
        false,
        true,
    );
    let parent_link = f.c.root.join("parent-link");
    symlink(&f.c.root, &parent_link).unwrap();
    let mut cmd = f.installed(&f.c.home, "p1", "904", true);
    cmd.env("SHIPMASTER_HOME", parent_link.join("data home"));
    moved(&document(run(cmd)), &file, "904", None, 5, false, true);
    assert_eq!(f.bytes(), listed);
    assert!(!f.folder().exists());
}
#[test]
fn on_the_installation_queue_the_project_is_a_name_of_that_queue() {
    let f = F::new("installation-project");
    let other = f.c.root.join("p2-project");
    fs::create_dir(&other).unwrap();
    fs::write(
        &f.file,
        format!(
            "[projects.p2]\npath = {}\n{}now = []\n",
            json!(other),
            f.header()
        ),
    )
    .unwrap();
    let listed = f.bytes();
    f.install("now = []\nnext = [\"p1 901\"]\n");
    let file = f.installation();
    let before = fs::read(&file).unwrap();
    for j in [false, true] {
        unknown(run(f.installed(&f.c.home, "p2", "901", j)), &file, j);
    }
    f.c.git(&["branch", "item/901-w"]);
    for j in [false, true] {
        blocked(
            &f,
            run(f.installed(&f.c.home, "p1", "901", j)),
            &file,
            "item_started",
            "item 901 has started: branch item/901-w exists",
            true,
            j,
        );
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(!file.with_file_name("queue.toml.orq").exists());
    f.c.git(&["branch", "-D", "item/901-w"]);
    f.install("now = [\"p1 901\"]\nnext = [\"p1 901\"]\n");
    let before = fs::read(&file).unwrap();
    let v = error(
        run(f.installed(&f.c.home, "p1", "901", true)),
        "queue_file_invalid",
        json!({"file":file}),
    );
    assert_eq!(
        v["why"],
        "queue.next entry `p1 901` repeats `p1 901` of queue.now"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    f.install("next = [\"p1 901\"]\n");
    let before = fs::read(&file).unwrap();
    for j in [false, true] {
        write_failed(
            run(f.installed(&f.c.home, "p1", "901", j)),
            &file,
            "it has no now list; add now = [] to its [queue] table",
            j,
        );
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(f.bytes(), listed);
    assert!(!f.folder().exists());
}
#[test]
fn a_bad_shipmaster_home_is_refused_before_the_list() {
    let f = F::new("bad-home");
    let listed = f.bytes();
    f.install("now = []\nnext = [\"p1 901\"]\n");
    let installed = fs::read(f.installation()).unwrap();
    f.c.write("relative/queue/queue.toml", "[queue]\nnow = []\n");
    for value in ["", "relative", "./relative"] {
        for j in [false, true] {
            let mut cmd = f.ready("p1", "901", j);
            cmd.env("SHIPMASTER_HOME", value);
            refusal(
                run(cmd),
                "installation_home_invalid",
                json!({"path":value}),
                [
                    &format!("SHIPMASTER_HOME is \"{value}\", not an absolute path"),
                    "shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong",
                    "set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line",
                ],
                j,
            );
            let mut cmd = f.command(&f.c.project, &["item", "ready"]);
            cmd.env("SHIPMASTER_HOME", value);
            if j {
                cmd.arg("--json");
            }
            usage(run(cmd), j);
            let mut cmd = f.ready("p1", "901", j);
            cmd.env("SHIPMASTER_HOME", value).env("ORQ_SESSION", "");
            refusal(
                run(cmd),
                "item_in_agent_session",
                json!({}),
                [
                    "shipmaster item ready does not run inside an agent session that shipmaster started",
                    SESSION_WHY,
                    SESSION_NEXT,
                ],
                j,
            );
        }
    }
    let link = f.c.root.join("data-link");
    symlink(f.data(), &link).unwrap();
    for j in [false, true] {
        let mut cmd = f.ready("p1", "901", j);
        cmd.env("SHIPMASTER_HOME", &link);
        refusal(
            run(cmd),
            "installation_home_invalid",
            json!({"path":link}),
            [
                &format!(
                    "the installation queue {} cannot be used",
                    link.join("queue/queue.toml").display()
                ),
                &format!("{} is a symlink", link.display()),
                "fix what the Why line says, or set SHIPMASTER_HOME to another folder; or give the queue file's path on the command line",
            ],
            j,
        );
    }
    assert_eq!(f.bytes(), listed);
    assert_eq!(fs::read(f.installation()).unwrap(), installed);
    assert!(!f.folder().exists());
    assert_eq!(files(&f.data()), [PathBuf::from("queue/queue.toml")]);
}
