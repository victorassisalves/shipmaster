//! Item 161: installation commands through the frozen CLI; no paid or remote tools.
#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use shipmaster_core::pending_shell_quote;
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const FORMS: [&[&str]; 7] = [
    &["queue"],
    &["queue", "--once"],
    &["start"],
    &["answer", "unknown", "hold"],
    &["answer", "unknown", "hold", "--json"],
    &["answer", "unknown", "retry", "--note"],
    &["close", "p1", "901", "--from-report"],
];
struct Fixture {
    c: Case,
    data: PathBuf,
    file: PathBuf,
    folder: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let c = Case::new(&format!("161-{name}"));
        fs::create_dir(c.root.join("other")).unwrap();
        c.init();
        c.write(".shipcraft.toml", include_str!("fixtures/shipcraft.toml"));
        for id in ["901", "902"] {
            c.write(
                &format!("docs/items/item-{id}-w.md"),
                &format!("# Item {id}: w\n\nLane: mechanical\nArea: a{id}\n"),
            );
        }
        c.git(&["add", "--all"]);
        c.git(&["commit", "-m", "items"]);
        for tool in ["gh", "codex", "claude", "shipcraft"] {
            let path = c.root.join("bin").join(tool);
            fs::write(
                &path,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' '{tool}' >> {}\nexit 97\n",
                    quote(&c.root.join("calls"))
                ),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let data = c.root.join("data home");
        let file = data.join("queue/queue.toml");
        let folder = data.join("queue/queue.toml.orq");
        Self {
            c,
            data,
            file,
            folder,
        }
    }
    fn queue_at(&self, path: &Path, now: &[&str], wip: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            format!(
                "[limits]\nwip = {wip}\n[projects.p1]\npath = {}\n[queue]\nnow = {}\n",
                json!(self.c.project),
                json!(now)
            ),
        )
        .unwrap();
    }
    fn install(&self) {
        self.queue_at(&self.file, &["p1 901"], 4);
    }
    fn list(&self) -> PathBuf {
        let q = self.c.root.join("listed.toml");
        self.queue_at(&q, &["p1 902"], 4);
        fs::create_dir_all(self.c.home.join(".shipmaster")).unwrap();
        fs::write(
            self.c.home.join(".shipmaster/queues"),
            format!("{}\n", q.display()),
        )
        .unwrap();
        q
    }
    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut c = self.c.clean_command(Path::new(BIN), cwd);
        c.env("SHIPMASTER_HOME", &self.data)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.c.root.join("bin").display(),
                    self.c.root.join("tools").display()
                ),
            )
            .env("LC_ALL", "C")
            .args(args);
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        run(self.command(&self.c.root.join("other"), args))
    }
    fn typed_args<'a>(&'a self, args: &[&'a str]) -> Vec<&'a str> {
        let mut a = args.to_vec();
        a.insert(1, self.file.to_str().unwrap());
        a
    }
    fn typed(&self, args: &[&str]) -> Output {
        self.run(&self.typed_args(args))
    }
    fn journal(&self, rows: &[Value]) {
        fs::create_dir_all(self.c.project.join(".git/orq")).unwrap();
        fs::write(
            self.c.project.join(".git/orq/journal.jsonl"),
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    }
    fn hold(&self, id: &str) -> File {
        let path = self.folder.join(format!("items/p1-{id}.lock"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("{}\n", json!({"v":1,"pid":4242,"project":"p1","id":id,"areas":format!("a{id}"),"since":"2026-12-10T10:00:00.000Z"}))).unwrap();
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap();
        f.try_lock().unwrap();
        f
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                !self.c.root.join("calls").exists(),
                "unexpected external tool call"
            );
        }
    }
}
fn run(mut c: Command) -> Output {
    let mut child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= end {
            child.kill().unwrap();
            panic!(
                "command exceeded 40 seconds: {c:?}: {:?}",
                child.wait_with_output().unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn same(found: &Output, typed: &Output) {
    assert_eq!(
        found.status.code(),
        typed.status.code(),
        "found: {found:?}, typed: {typed:?}"
    );
    assert_eq!(text(&found.stdout), text(&typed.stdout));
    assert_eq!(text(&found.stderr), text(&typed.stderr));
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn doc(out: &Output) -> Value {
    ok(out);
    serde_json::from_slice(&out.stdout).unwrap()
}
fn usage(out: &Output, args: &[&str]) {
    assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
    let tail = match args[0] {
        "queue" => "queue <file> [--once]",
        "start" => "start <file>",
        "answer" => "answer <file> <id> <choice> [--note] [--json]",
        "close" => "close <file> <project> <id>... --from-report|--pr=<number>",
        "run" => "run <project> <item> [--dry-run] | shipmaster --version",
        _ => unreachable!(),
    };
    let line = format!("shipmaster: usage: shipmaster {tail}");
    if args.contains(&"--json") {
        assert!(out.stderr.is_empty());
        let d: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            d,
            json!({"schema":"shipmaster-error","version":1,"command":args[0],"code":"usage","by":"shipmaster","what":line.strip_prefix("shipmaster: usage: ").unwrap(),"why":"","next":"","lines":[line],"text":line,"args":{}})
        );
    } else {
        assert!(out.stdout.is_empty());
        assert_eq!(text(&out.stderr), format!("{line}\n"));
    }
}
fn invalid(out: &Output, args: &[&str], path: &str, what: &str, why: &str, next: &str) {
    assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
    let lines = [
        format!("shipmaster refused: {what}"),
        format!("Why: {why}"),
        format!("Next: {next}"),
    ];
    let body = lines.join("\n");
    if args.contains(&"--json") {
        assert!(out.stderr.is_empty());
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"schema":"shipmaster-error","version":1,"command":args[0],"code":"installation_home_invalid","by":"shipmaster","what":what,"why":why,"next":next,"lines":lines,"text":body,"args":{"path":path.trim()}})
        );
    } else {
        assert!(out.stdout.is_empty());
        assert_eq!(text(&out.stderr), format!("{body}\n"));
    }
}
const VARIABLE_WHY: &str = "shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong";
const VARIABLE_NEXT: &str = "set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line";
fn snapshot(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(path: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        let bytes = if meta.file_type().is_symlink() {
            fs::read_link(path)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec()
        } else if meta.is_file() {
            fs::read(path).unwrap()
        } else {
            vec![]
        };
        out.push((path.into(), bytes));
        if meta.is_dir() {
            for entry in fs::read_dir(path).unwrap() {
                walk(&entry.unwrap().path(), out);
            }
        }
    }
    let mut out = vec![];
    walk(path, &mut out);
    out.sort();
    out
}
fn attempt(id: &str, result: &str) -> Vec<Value> {
    vec![
        json!({"v":1,"kind":"start","item":id,"phase":"green","attempt":1,"at":"2026-12-10T10:00:00.000Z","agent":"claude","model":null,"effort":null,"pack":"none","red_commit":null,"lock":null}),
        json!({"v":1,"kind":"end","item":id,"phase":"green","attempt":1,"at":"2026-12-10T10:05:00.000Z","result":result,"exit":0,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null}),
    ]
}
const ID: &str = "p1/901/refused/green-1";
const DONE: &str = "shipmaster queue: done: no child runs, no item lock is held, and nothing in Now can start that this shipmaster queue has not started already; shipmaster status says why the others wait";
const ONCE: &str =
    "shipmaster queue: done (--once): every child this shipmaster queue started has ended\n";
const MISSING_NEXT: &str =
    "give the queue file's path with --queue=<file>, or run the item without --queue";
impl Fixture {
    fn list_path(&self) -> PathBuf {
        self.c.home.join(".shipmaster/queues")
    }
    fn refused_item(&self) {
        self.install();
        self.journal(&attempt("901", "refused"));
    }
    fn answer_row(&self) -> Value {
        let bytes = fs::read_to_string(self.folder.join("answers.jsonl")).unwrap();
        assert_eq!(bytes.lines().count(), 1, "{bytes}");
        assert!(bytes.ends_with('\n'));
        serde_json::from_str(bytes.trim_end()).unwrap()
    }
    fn clear_answers(&self) {
        let p = self.folder.join("answers.jsonl");
        if p.exists() {
            fs::remove_file(p).unwrap();
        }
    }
    fn input(&self, args: &[&str], note: &str) -> Output {
        use std::io::Write;
        let mut c = self.command(&self.c.root.join("other"), args);
        // Write the small note through a file: run() still enforces its normal deadline.
        let path = self.c.root.join("stdin");
        File::create(&path)
            .unwrap()
            .write_all(note.as_bytes())
            .unwrap();
        c.stdin(File::open(path).unwrap());
        run(c)
    }
    fn queue_flag(&self) -> String {
        format!("--queue={}", self.file.display())
    }
    fn run_args<'a>(&'a self, flag: &'a str) -> Vec<&'a str> {
        vec![
            "run",
            self.c.project.to_str().unwrap(),
            "901",
            "--worktree",
            flag,
        ]
    }
}
fn wait_for(mut predicate: impl FnMut() -> bool, seconds: u64, message: &str) {
    let end = Instant::now() + Duration::from_secs(seconds);
    while !predicate() {
        assert!(Instant::now() < end, "{message}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn signal(pid: u32, name: &str) {
    let status = Command::new("/bin/kill")
        .args([name, &pid.to_string()])
        .status()
        .unwrap();
    assert!(status.success());
}
struct QueueChild(std::process::Child);
impl Drop for QueueChild {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            self.0.kill().unwrap();
        }
        self.0.wait().unwrap();
    }
}
fn without_file(body: &str, f: &Fixture) -> String {
    let file = pending_shell_quote(f.file.to_str().unwrap());
    body.replace(&format!("shipmaster status {file}"), "shipmaster status")
        .replace(&format!("shipmaster start {file}"), "shipmaster start")
        .replace(&format!("shipmaster pending {file}"), "shipmaster pending")
        // Typed answer refusals also name the file bare in their prose.
        .replace(
            &format!("shipmaster pending {}", f.file.display()),
            "shipmaster pending",
        )
        .replace(&format!("shipmaster answer {file}"), "shipmaster answer")
}
fn normalize_time(value: &mut Value) {
    if let Some(object) = value.as_object_mut() {
        if object.contains_key("at") {
            object.insert("at".into(), json!("<time>"));
        }
        for value in object.values_mut() {
            normalize_time(value);
        }
    } else if let Some(array) = value.as_array_mut() {
        for value in array {
            normalize_time(value);
        }
    }
}
fn refusal_equivalent(found: &Output, typed: &Output, f: &Fixture, json: bool) {
    assert_eq!(typed.status.code(), Some(1), "{typed:?}");
    assert_eq!(found.status.code(), Some(1), "{found:?}");
    if json {
        assert!(found.stderr.is_empty());
        let mut want: Value = serde_json::from_slice(&typed.stdout).unwrap();
        // All keys and values stay, except the commands in the human instructions.
        for key in ["why", "next", "text"] {
            want[key] = json!(without_file(want[key].as_str().unwrap(), f));
        }
        for line in want["lines"].as_array_mut().unwrap() {
            *line = json!(without_file(line.as_str().unwrap(), f));
        }
        assert_eq!(
            serde_json::from_slice::<Value>(&found.stdout).unwrap(),
            want
        );
    } else {
        assert!(found.stdout.is_empty());
        assert_eq!(text(&found.stderr), without_file(text(&typed.stderr), f));
    }
}
fn missing(out: &Output, path: Option<&Path>) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty());
    let why = match path {
        Some(p) => format!("--queue with no value names the installation queue, {}, and it does not exist", p.display()),
        None => "--queue with no value names the installation queue, and shipmaster has no data folder: SHIPMASTER_HOME is not set and HOME is not the path of a folder".into(),
    };
    assert_eq!(
        text(&out.stderr),
        format!(
            "shipmaster refused: shipmaster run --queue finds no installation queue\nWhy: {why}\nNext: {MISSING_NEXT}\n"
        )
    );
}

#[test]
fn start_starts_the_installation_queue_without_a_path() {
    let f = Fixture::new("start");
    f.queue_at(&f.file, &[], 4);
    let out = f.run(&["start"]);
    ok(&out);
    let body = text(&out.stdout);
    let prefix = format!(
        "shipmaster start: started shipmaster queue {}, pid ",
        f.file.display()
    );
    let pid: u32 = body
        .strip_prefix(&prefix)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        body,
        format!(
            "{prefix}{pid}, log {}/queue.log\nNext: shipmaster status shows each item and why it waits\n",
            f.folder.display()
        )
    );
    let log = f.folder.join("queue.log");
    wait_for(
        || fs::read_to_string(&log).is_ok_and(|s| s.lines().any(|l| l == DONE)),
        10,
        "queue did not finish",
    );
    let log = fs::read_to_string(log).unwrap();
    assert_eq!(
        log.lines().next().unwrap(),
        format!("shipmaster start: starting {BIN} queue")
    );
    assert!(!f.list_path().exists());
}

#[test]
fn queue_runs_the_installation_queue_and_start_names_no_file() {
    let f = Fixture::new("queue-loop");
    f.install();
    let _held = f.hold("901");
    let stdout = f.c.root.join("queue.stdout");
    let stderr = f.c.root.join("queue.stderr");
    let mut cmd = f.command(&f.c.root.join("other"), &["queue"]);
    let mut child = QueueChild(
        cmd.stdout(File::create(&stdout).unwrap())
            .stderr(File::create(&stderr).unwrap())
            .spawn()
            .unwrap(),
    );
    let first =
        "shipmaster queue: waiting for item locks: p1/901; shipmaster status shows their holders";
    wait_for(
        || {
            fs::read_to_string(&stdout)
                .unwrap()
                .lines()
                .any(|l| l == first)
        },
        20,
        "no installation waiting line",
    );
    let typed = f.typed(&["start"]);
    ok(&typed);
    let out = f.run(&["start"]);
    ok(&out);
    let want = without_file(text(&typed.stdout), &f)
        .replace(
            &format!("{}/queue.log", f.folder.display()),
            &pending_shell_quote(&f.folder.join("queue.log").display().to_string()),
        )
        .replace(
            &format!("{}/logs/<project>-<id>.log", f.folder.display()),
            &pending_shell_quote(
                &f.folder
                    .join("logs/<project>-<id>.log")
                    .display()
                    .to_string(),
            ),
        );
    assert_eq!(text(&out.stdout), want);
    // Only a new plan after the 30-second re-read can see this second held item.
    let _second = f.hold("902");
    f.queue_at(&f.file, &["p1 901", "p1 902"], 4);
    wait_for(
        || {
            fs::read_to_string(&stdout).unwrap().lines().any(|l| l == "shipmaster queue: waiting for item locks: p1/901, p1/902; shipmaster status shows their holders")
        },
        60,
        "re-read lost the installation flag",
    );
    signal(child.0.id(), "-TERM");
    wait_for(
        || child.0.try_wait().unwrap().is_some(),
        10,
        "queue ignored SIGTERM",
    );
    assert_eq!(child.0.wait().unwrap().code(), Some(143));
    let body = fs::read_to_string(stdout).unwrap();
    assert!(body.lines().any(|l| l == "shipmaster queue: stopped by SIGTERM; it starts nothing more and sends no signal to a child; children this shipmaster queue started still running: 0; shipmaster status shows what still runs"), "{body}");
    assert!(!body.contains(f.file.to_str().unwrap()), "{body}");
    assert_eq!(fs::read(stderr).unwrap(), b"");
    assert!(!f.list_path().exists());
}

#[test]
fn the_installation_file_never_goes_in_the_list() {
    let f = Fixture::new("list");
    f.queue_at(&f.file, &[], 4);
    let out = f.run(&["queue", "--once"]);
    ok(&out);
    assert_eq!(text(&out.stdout), ONCE);
    assert!(f.folder.join("queue.lock").is_file());
    assert!(!f.list_path().exists());
    let typed = f.typed(&["queue", "--once"]);
    same(&out, &typed);
    assert_eq!(
        fs::read_to_string(f.list_path()).unwrap(),
        format!("{}\n", f.file.display())
    );
}

#[test]
fn answer_answers_the_installation_queue_with_two_words() {
    let f = Fixture::new("answer");
    f.refused_item();
    // A noted retry needs a clean worktree, as the existing note contract requires.
    let worktree = PathBuf::from(format!("{}.orq/item-901", f.c.project.display()));
    f.c.git(&[
        "worktree",
        "add",
        "-b",
        "item/901-w",
        worktree.to_str().unwrap(),
    ]);
    let note = "keep this note\nsecond line é";
    let note_args = ["answer", ID, "retry", "--note"];
    let noted = f.input(&f.typed_args(&note_args), note);
    ok(&noted);
    let mut want = f.answer_row();
    f.clear_answers();
    for (choice, json) in [("hold", false), ("retry", true)] {
        let mut args = vec!["answer", ID, choice];
        if json {
            args.push("--json");
        }
        let typed = f.typed(&args);
        ok(&typed);
        let mut expected_row = f.answer_row();
        f.clear_answers();
        let found = f.run(&args);
        ok(&found);
        let mut row = f.answer_row();
        assert_eq!(row["id"], ID);
        assert_eq!(row["choice"], choice);
        assert_eq!(row["at_row"], "2026-12-10T10:05:00.000Z");
        shipmaster_core::Timestamp::parse(row["at"].as_str().unwrap()).unwrap();
        normalize_time(&mut row);
        normalize_time(&mut expected_row);
        assert_eq!(row, expected_row);
        if json {
            let mut expected = doc(&typed);
            let mut actual = doc(&found);
            assert_eq!(actual["schema"], "shipmaster-answer");
            assert_eq!(actual["version"], 1);
            assert_eq!(actual["file"], json!(f.file.canonicalize().unwrap()));
            normalize_time(&mut expected);
            normalize_time(&mut actual);
            assert_eq!(actual, expected);
        } else {
            same(&found, &typed);
        }
        f.clear_answers();
    }
    let out = f.input(&note_args, note);
    same(&out, &noted);
    let mut row = f.answer_row();
    assert_eq!(row["note"], note);
    normalize_time(&mut want);
    normalize_time(&mut row);
    assert_eq!(row, want);
}

#[test]
fn answer_refusals_name_no_file() {
    let f = Fixture::new("answer-refusal");
    f.refused_item();
    for (id, choice) in [("unknown", "hold"), (ID, "test_wrong")] {
        for json in [false, true] {
            let mut args = vec!["answer", id, choice];
            if json {
                args.push("--json");
            }
            let typed = f.typed(&args);
            let found = f.run(&args);
            refusal_equivalent(&found, &typed, &f, json);
        }
    }
    fs::create_dir_all(f.folder.join("answers.jsonl")).unwrap();
    for json in [false, true] {
        let mut args = vec!["answer", ID, "retry"];
        if json {
            args.push("--json");
        }
        let typed = f.typed(&args);
        let found = f.run(&args);
        assert_eq!(found.status.code(), Some(1), "{found:?}");
        let raw_path = f.folder.join("answers.jsonl").display().to_string();
        let rewrite = |s: &str| {
            without_file(s, &f).replace(
                &format!("in {raw_path})"),
                &format!("in {})", pending_shell_quote(&raw_path)),
            )
        };
        if json {
            let mut want: Value = serde_json::from_slice(&typed.stdout).unwrap();
            for key in ["why", "next", "text"] {
                want[key] = json!(rewrite(want[key].as_str().unwrap()));
            }
            for line in want["lines"].as_array_mut().unwrap() {
                *line = json!(rewrite(line.as_str().unwrap()));
            }
            assert_eq!(
                serde_json::from_slice::<Value>(&found.stdout).unwrap(),
                want
            );
        } else {
            assert_eq!(text(&found.stderr), rewrite(text(&typed.stderr)));
            assert!(found.stdout.is_empty());
        }
    }
}

#[test]
fn close_closes_on_the_installation_queue_when_the_first_word_is_a_project() {
    let f = Fixture::new("close");
    f.refused_item();
    let args = ["close", "p1", "901", "--pr=7"];
    let typed = f.typed(&args);
    ok(&typed);
    let mut want: Vec<Value> = fs::read_to_string(f.c.project.join(".git/orq/journal.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    f.journal(&attempt("901", "refused"));
    let found = f.run(&args);
    same(&found, &typed);
    let mut rows: Vec<Value> = fs::read_to_string(f.c.project.join(".git/orq/journal.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2]["kind"], "closed");
    assert_eq!(rows[2]["evidence"]["ref"], "7");
    for row in &mut rows {
        normalize_time(row);
    }
    for row in &mut want {
        normalize_time(row);
    }
    assert_eq!(rows, want);
    let args = ["close", "absent", "901", "--pr=7"];
    let typed = f.typed(&args);
    let found = f.run(&args);
    assert_eq!(typed.status.code(), Some(1));
    same(&found, &typed);
    assert!(text(&found.stderr).contains(&format!(
        "project absent is not in queue file {}",
        f.file.display()
    )));
}

#[test]
fn close_tells_a_file_from_a_project_name() {
    let f = Fixture::new("close-word");
    f.journal(&attempt("901", "refused"));
    let cwd = f.c.root.join("other");
    let long = "a".repeat(41);
    for name in ["q.toml", "./p1q", "p_1", long.as_str()] {
        f.queue_at(&cwd.join(name), &["p1 901"], 4);
        let out = run(f.command(&cwd, &["close", name, "p1", "901", "--pr=7"]));
        ok(&out);
        f.journal(&attempt("901", "refused"));
    }
    let out = run(f.command(&cwd, &["close", "P9", "p1", "901", "--pr=7"]));
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("queue file P9 cannot be read"));
    for args in [
        &["close", "p1q", "p1", "901", "--pr=7"][..],
        &["close", "p1q", "p1", "901", "--from-report"],
        &["close", "p1q", "901", "--pr=7"],
        &["close", "p1", "--pr=7"],
        &["close", "my-p1", "p1", "901", "--pr=7"],
    ] {
        usage(&run(f.command(&cwd, args)), args);
    }
    f.install();
    let args = ["close", "p1q", "901", "--pr=7"];
    let out = run(f.command(&cwd, &args));
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(text(&out.stderr).contains(&format!(
        "project p1q is not in queue file {}",
        f.file.display()
    )));
}

#[test]
fn a_bare_queue_flag_reads_the_installation_queue() {
    let f = Fixture::new("run");
    f.install();
    let _held = f.hold("901");
    let typed = f.run(&f.run_args(&f.queue_flag()));
    assert_eq!(typed.status.code(), Some(1), "{typed:?}");
    assert!(text(&typed.stderr).contains("4242"), "{typed:?}");
    same(&f.run(&f.run_args("--queue")), &typed);
}

#[test]
fn a_bare_queue_flag_with_no_installation_queue_is_refused() {
    for shape in ["missing", "empty", "state"] {
        let f = Fixture::new(&format!("missing-{shape}"));
        match shape {
            "missing" => {}
            "empty" => fs::create_dir(&f.data).unwrap(),
            "state" => fs::create_dir_all(&f.folder).unwrap(),
            _ => unreachable!(),
        }
        f.list();
        missing(&f.run(&f.run_args("--queue")), Some(&f.file));
        let mut c = f.command(&f.c.root.join("other"), &f.run_args("--queue"));
        c.env_remove("HOME").env_remove("SHIPMASTER_HOME");
        missing(&run(c), None);
        for extra in ["--queue".to_owned(), f.queue_flag()] {
            let mut args = f.run_args("--queue");
            args.push(&extra);
            usage(&f.run(&args), &args);
        }
        // Dry run's shipcraft status is real fixture output, never a remote call.
        let tool = f.c.root.join("bin/shipcraft");
        fs::write(&tool, format!("#!/bin/sh\nprintf '%s\\n' shipcraft >> {}\n[ \"$*\" = status ] || exit 97\n/bin/cat {}\n", quote(&f.c.root.join("calls")), quote(&support::fixture("status.txt")))).unwrap();
        let base = f.run(&["run", f.c.project.to_str().unwrap(), "901", "--dry-run"]);
        ok(&base);
        let queued = f.run(&[
            "run",
            f.c.project.to_str().unwrap(),
            "901",
            "--queue",
            "--dry-run",
        ]);
        same(&queued, &base);
        assert_eq!(
            fs::read_to_string(f.c.root.join("calls")).unwrap(),
            "shipcraft\nshipcraft\n"
        );
        fs::remove_file(f.c.root.join("calls")).unwrap();
    }
}

#[test]
fn a_bad_shipmaster_home_refuses_the_commands_given_no_file() {
    let f = Fixture::new("bad-home");
    f.refused_item();
    let mut forms = FORMS.to_vec();
    let run_args = f.run_args("--queue");
    forms.push(&run_args);
    for value in ["", "relative"] {
        for args in &forms {
            let mut c = f.command(&f.c.root.join("other"), args);
            c.env("SHIPMASTER_HOME", value);
            invalid(
                &run(c),
                args,
                value,
                &format!("SHIPMASTER_HOME is \"{value}\", not an absolute path"),
                VARIABLE_WHY,
                VARIABLE_NEXT,
            );
        }
        // A bad installation place is the exact refusal discovery already gives.
        let args = ["answer", "unknown", "hold", "--json"];
        let mut c = f.command(&f.c.root.join("other"), &args);
        c.env("SHIPMASTER_HOME", value);
        let v: Value = serde_json::from_slice(&run(c).stdout).unwrap();
        assert_eq!(v["command"], "answer");
        for args in [
            vec!["queue", "--once", f.file.to_str().unwrap()],
            vec!["answer", f.file.to_str().unwrap(), "unknown", "hold"],
        ] {
            let mut c = f.command(&f.c.root.join("other"), &args);
            c.env_remove("SHIPMASTER_HOME");
            let base = run(c);
            let mut c = f.command(&f.c.root.join("other"), &args);
            c.env("SHIPMASTER_HOME", value);
            same(&run(c), &base);
        }
    }
    // Non-regular installation file: no implicit command may fall back to the list.
    fs::remove_file(&f.file).unwrap();
    fs::create_dir(&f.file).unwrap();
    for args in &forms {
        let mut baseline = f.command(&f.c.root.join("other"), &["status"]);
        if args.contains(&"--json") {
            baseline.arg("--json");
        }
        let baseline = run(baseline);
        let out = f.run(args);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        if args.contains(&"--json") {
            let mut want: Value = serde_json::from_slice(&baseline.stdout).unwrap();
            want["command"] = json!("answer");
            assert_eq!(serde_json::from_slice::<Value>(&out.stdout).unwrap(), want);
        } else {
            same(&out, &baseline);
        }
    }
}

#[test]
fn with_no_installation_queue_the_commands_give_their_usage_as_today() {
    for shape in ["missing", "empty", "state"] {
        let f = Fixture::new(&format!("control-{shape}"));
        match shape {
            "missing" => {}
            "empty" => fs::create_dir(&f.data).unwrap(),
            "state" => fs::create_dir_all(&f.folder).unwrap(),
            _ => unreachable!(),
        }
        f.list();
        let data = snapshot(&f.data);
        let list = snapshot(&f.c.home.join(".shipmaster"));
        for cwd in [&f.c.root.join("other"), &f.c.project] {
            for args in FORMS {
                usage(&run(f.command(cwd, args)), args);
            }
        }
        assert_eq!(snapshot(&f.data), data);
        assert_eq!(snapshot(&f.c.home.join(".shipmaster")), list);
    }
}

#[test]
fn inside_an_agent_session_no_command_reads_the_installation() {
    let f = Fixture::new("session");
    f.install();
    let before = snapshot(&f.data);
    for marker in ["SHIPMASTER_SESSION", "ORQ_SESSION"] {
        for home in [f.data.to_str().unwrap(), "relative"] {
            for args in FORMS
                .into_iter()
                .chain([&["close", "p1", "901", "902", "--from-report"][..]])
            {
                let mut c = f.command(&f.c.root.join("other"), args);
                c.env(marker, "").env("SHIPMASTER_HOME", home);
                usage(&run(c), args);
            }
            let mut typed = f.command(&f.c.root.join("other"), &f.run_args(&f.queue_flag()));
            typed.env(marker, "").env("SHIPMASTER_HOME", home);
            let typed = run(typed);
            assert_eq!(typed.status.code(), Some(1), "{typed:?}");
            let mut c = f.command(&f.c.root.join("other"), &f.run_args("--queue"));
            c.env(marker, "").env("SHIPMASTER_HOME", home);
            same(&run(c), &typed);
        }
    }
    assert_eq!(snapshot(&f.data), before);
}

#[test]
fn pending_prints_a_run_command_that_reaches_the_installation_queue() {
    let f = Fixture::new("pending-run");
    f.refused_item();
    let typed = doc(&f.typed(&["pending", "--json"]));
    let found = doc(&f.run(&["pending", "--json"]));
    let mut argv = typed["entries"][0]["command"]["argv"]
        .as_array()
        .unwrap()
        .clone();
    let flag = json!(f.queue_flag());
    assert!(argv.contains(&flag));
    for arg in &mut argv {
        if *arg == flag {
            *arg = json!("--queue");
        }
    }
    assert_eq!(found["entries"][0]["command"]["argv"], json!(argv));
    let _held = f.hold("901");
    let args: Vec<&str> = argv.iter().skip(1).map(|v| v.as_str().unwrap()).collect();
    let out = f.run(&args);
    let typed_args: Vec<&str> = typed["entries"][0]["command"]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .map(|v| v.as_str().unwrap())
        .collect();
    let expected = f.run(&typed_args);
    assert_eq!(expected.status.code(), Some(1));
    assert!(text(&expected.stderr).contains("4242"));
    same(&out, &expected);
}
