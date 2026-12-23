//! Item 153: installation discovery through the frozen CLI; no paid or remote tools.
#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use shipmaster_core::pending_shell_quote;
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const FORMS: [&[&str]; 7] = [
    &["status"],
    &["status", "--json"],
    &["pending"],
    &["pending", "--json"],
    &["wait", "p1", "901"],
    &["watch", "p1", "901"],
    &["watch", "p1", "901", "--json"],
];
struct Fixture {
    c: Case,
    data: PathBuf,
    file: PathBuf,
    folder: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let c = Case::new(&format!("153-{name}"));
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
    fn equivalent(&self, cwd: &Path, args: &[&str]) -> Output {
        let typed = run(self.command(cwd, &self.typed_args(args)));
        let found = run(self.command(cwd, args));
        same(&found, &typed);
        found
    }
    fn journal(&self, rows: &[Value]) {
        fs::create_dir_all(self.c.project.join(".git/orq")).unwrap();
        fs::write(
            self.c.project.join(".git/orq/journal.jsonl"),
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    }
    fn hold(&self) -> File {
        let path = self.folder.join("items/p1-901.lock");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("{}\n", json!({"v":1,"pid":4242,"project":"p1","id":"901","areas":"a901","since":"2026-12-10T10:00:00.000Z"}))).unwrap();
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap();
        f.try_lock().unwrap();
        fs::create_dir_all(self.folder.join("steps")).unwrap();
        fs::write(
            self.folder.join("steps/p1-901.step"),
            "{\"v\":1,\"pid\":4242,\"step\":\"merge_wait\"}\n",
        )
        .unwrap();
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
        "status" => "status <file> [--json]",
        "pending" => "pending <file> [--json]",
        "wait" => "wait [<file>] <project> <id> [--after-merge] [--timeout=<minutes>]",
        "watch" => {
            "watch <file> <project> <id> [--json] [--after=<cursor>] [--limit=<n>] [--follow]"
        }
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
const PLACE_NEXT: &str = "fix what the Why line says, or set SHIPMASTER_HOME to another folder; or give the queue file's path on the command line";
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
fn replace_line(out: &Output, old: &str, new: &str) -> String {
    let body = text(&out.stdout);
    assert_eq!(
        body.lines().filter(|l| *l == old).count(),
        1,
        "missing expected line {old:?}: {body}"
    );
    body.lines()
        .map(|l| if l == old { new } else { l })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

#[test]
fn status_and_pending_read_the_installation_queue_from_any_folder() {
    let f = Fixture::new("read");
    f.install();
    let before = snapshot(&f.data);
    for cwd in [&f.c.root.join("other"), &f.c.project, &f.c.home, &f.data] {
        for args in [
            &["status", "--json"][..],
            &["pending", "--json"],
            &["status"],
        ] {
            let out = f.equivalent(cwd, args);
            ok(&out);
            if args.contains(&"--json") {
                assert_eq!(doc(&out)["file"], json!(f.file.canonicalize().unwrap()));
            }
        }
    }
    let link = f.c.root.join("parent-link");
    symlink(&f.c.root, &link).unwrap();
    let mut cmd = f.command(&f.c.root.join("other"), &["status", "--json"]);
    cmd.env("SHIPMASTER_HOME", link.join("data home"));
    let out = run(cmd);
    assert_eq!(doc(&out)["file"], json!(f.file.canonicalize().unwrap()));
    assert_eq!(snapshot(&f.data), before);
}

#[test]
fn the_installation_queue_comes_before_the_list() {
    let f = Fixture::new("priority");
    f.install();
    let listed = f.list();
    for cwd in [&f.c.project, &f.c.root.join("other")] {
        for name in ["status", "pending"] {
            let out = run(f.command(cwd, &[name, "--json"]));
            assert_eq!(doc(&out)["file"], json!(f.file));
        }
    }
    let held = f.hold();
    let out = f.run(&["wait", "p1", "901"]);
    assert_eq!(out.status.code(), Some(10), "{out:?}");
    drop(held);
    fs::remove_file(&f.file).unwrap();
    for name in ["status", "pending"] {
        let out = run(f.command(&f.c.project, &[name, "--json"]));
        assert_eq!(doc(&out)["file"], json!(listed));
        let out = f.run(&[name]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(text(&out.stderr).contains("no queue file in"));
    }
}

#[test]
fn with_no_installation_queue_the_commands_behave_as_today() {
    for shape in ["missing", "empty", "state", "top", "other-name"] {
        let f = Fixture::new(shape);
        match shape {
            "missing" => {}
            "empty" => fs::create_dir(&f.data).unwrap(),
            "state" => fs::create_dir_all(&f.folder).unwrap(),
            "top" => f.queue_at(&f.data.join("queue.toml"), &["p1 901"], 4),
            "other-name" => f.queue_at(&f.data.join("queue/q.toml"), &["p1 901"], 4),
            _ => unreachable!(),
        }
        let before = snapshot(&f.data);
        for args in FORMS {
            usage(&f.run(args), args);
        }
        assert_eq!(snapshot(&f.data), before);
    }
}

#[test]
fn without_shipmaster_home_the_platform_folder_is_used() {
    let f = Fixture::new("default");
    let platform = if cfg!(target_os = "macos") {
        f.c.home.join("Library/Application Support/Shipmaster")
    } else {
        f.c.home.join(".local/share/shipmaster")
    };
    let xdg = f.c.root.join("xdg");
    f.queue_at(&platform.join("queue/queue.toml"), &["p1 901"], 4);
    f.queue_at(&xdg.join("shipmaster/queue/queue.toml"), &["p1 902"], 4);
    for value in [
        None,
        Some(""),
        Some("relative"),
        Some("./xdg"),
        Some(xdg.to_str().unwrap()),
    ] {
        let expected = if !cfg!(target_os = "macos") && value == Some(xdg.to_str().unwrap()) {
            xdg.join("shipmaster/queue/queue.toml")
        } else {
            platform.join("queue/queue.toml")
        };
        for name in ["status", "pending"] {
            let mut c = f.command(&f.c.root.join("other"), &[name, "--json"]);
            c.env_remove("SHIPMASTER_HOME");
            if let Some(value) = value {
                c.env("XDG_DATA_HOME", value);
            }
            assert_eq!(doc(&run(c))["file"], json!(expected));
        }
    }
    for home in [None, Some("relative"), Some("")] {
        for args in FORMS {
            let mut c = f.command(&f.c.root.join("other"), args);
            c.env_remove("SHIPMASTER_HOME").env("XDG_DATA_HOME", &xdg);
            if let Some(home) = home {
                c.env("HOME", home);
            } else {
                c.env_remove("HOME");
            }
            usage(&run(c), args);
        }
    }
}

#[test]
fn a_shipmaster_home_that_is_not_absolute_is_refused_before_the_list() {
    let f = Fixture::new("invalid-home");
    f.install();
    f.list();
    f.queue_at(
        &f.c.project.join("relative/queue/queue.toml"),
        &["p1 901"],
        4,
    );
    for value in ["", "relative", "./relative", "bad\nvalue"] {
        let clean = value.replace('\n', "");
        for args in FORMS {
            let mut c = f.command(&f.c.project, args);
            c.env("SHIPMASTER_HOME", value);
            invalid(
                &run(c),
                args,
                &clean,
                &format!("SHIPMASTER_HOME is \"{clean}\", not an absolute path"),
                VARIABLE_WHY,
                VARIABLE_NEXT,
            );
        }
    }
    for args in [
        &["status", "one", "two"][..],
        &["pending", "--unknown"],
        &["wait", "p1", "Bad"],
        &["wait", "p1", "901", "--timeout=0"],
        &["watch", "p1"],
        &["watch", "p1", "Bad", "--json"],
        &["watch", "p1", "901", "--follow", "--json"],
    ] {
        let mut c = f.command(&f.c.project, args);
        c.env("SHIPMASTER_HOME", "relative");
        usage(&run(c), args);
    }
}

#[test]
fn a_typed_file_never_reads_shipmaster_home() {
    let f = Fixture::new("typed");
    f.install();
    // A terminal journal row makes wait end promptly, with no external PR lookup.
    f.journal(&[json!({"v":1,"kind":"merged","item":"901","at":"2026-12-10T11:00:00.000Z","pr":13,"head":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","merge_commit":"cccccccccccccccccccccccccccccccccccccccc","branch":"item/901-w","lock":null})]);
    let mut commands: Vec<Vec<&str>> = FORMS.iter().map(|a| f.typed_args(a)).collect();
    let missing = f.c.root.join("missing-project");
    commands.extend([
        vec!["report", missing.to_str().unwrap()],
        vec!["item", "check", f.c.project.to_str().unwrap(), "901"],
    ]);
    for args in commands {
        let mut base = f.command(&f.c.root.join("other"), &args);
        base.env_remove("SHIPMASTER_HOME");
        let base = run(base);
        assert_ne!(base.status.code(), Some(2), "{args:?}: {base:?}");
        for value in ["", "relative", f.c.root.join("missing").to_str().unwrap()] {
            let mut c = f.command(&f.c.root.join("other"), &args);
            c.env("SHIPMASTER_HOME", value);
            same(&run(c), &base);
        }
    }
}

#[test]
fn a_link_or_another_kind_in_the_installation_place_is_refused() {
    for shape in [
        "data-link",
        "data-file",
        "queue-link",
        "queue-file",
        "file-link",
        "dangling",
        "folder",
        "fifo",
    ] {
        let f = Fixture::new(shape);
        f.list();
        let target = f.c.root.join("target");
        f.queue_at(&target.join("queue/queue.toml"), &["p1 901"], 4);
        let (bad, reason) = match shape {
            "data-link" => {
                symlink(&target, &f.data).unwrap();
                (f.data.clone(), "is a symlink")
            }
            "data-file" => {
                fs::write(&f.data, "x").unwrap();
                (f.data.clone(), "is not a folder")
            }
            "queue-link" => {
                fs::create_dir(&f.data).unwrap();
                symlink(target.join("queue"), f.data.join("queue")).unwrap();
                (f.data.join("queue"), "is a symlink")
            }
            "queue-file" => {
                fs::create_dir(&f.data).unwrap();
                fs::write(f.data.join("queue"), "x").unwrap();
                (f.data.join("queue"), "is not a folder")
            }
            _ => {
                fs::create_dir_all(f.file.parent().unwrap()).unwrap();
                match shape {
                    "file-link" => symlink(target.join("queue/queue.toml"), &f.file).unwrap(),
                    "dangling" => symlink(target.join("missing"), &f.file).unwrap(),
                    "folder" => fs::create_dir(&f.file).unwrap(),
                    "fifo" => {
                        assert!(
                            Command::new("/usr/bin/mkfifo")
                                .arg(&f.file)
                                .status()
                                .unwrap()
                                .success()
                        );
                    }
                    _ => unreachable!(),
                }
                (
                    f.file.clone(),
                    if matches!(shape, "file-link" | "dangling") {
                        "is a symlink"
                    } else {
                        "is not a regular file"
                    },
                )
            }
        };
        let before = snapshot(&target);
        let suffixes = if shape == "data-link" {
            vec!["", "/", "/.", "//"]
        } else {
            vec![""]
        };
        for suffix in suffixes {
            for args in FORMS {
                let mut c = f.command(&f.c.project, args);
                c.env("SHIPMASTER_HOME", format!("{}{suffix}", f.data.display()));
                invalid(
                    &run(c),
                    args,
                    bad.to_str().unwrap(),
                    &format!("the installation queue {} cannot be used", f.file.display()),
                    &format!("{} {reason}", bad.display()),
                    PLACE_NEXT,
                );
            }
        }
        assert_eq!(snapshot(&target), before);
    }
    let f = Fixture::new("unreadable");
    f.install();
    f.list();
    fs::set_permissions(&f.data, fs::Permissions::from_mode(0o000)).unwrap();
    let outputs: Vec<_> = FORMS.iter().map(|args| f.run(args)).collect();
    fs::set_permissions(&f.data, fs::Permissions::from_mode(0o755)).unwrap();
    for (args, out) in FORMS.into_iter().zip(outputs) {
        let path = f.data.join("queue");
        let why = if args.contains(&"--json") {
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
        assert!(
            why.starts_with(&format!("cannot read {}: ", path.display())),
            "{out:?}"
        );
        assert!(why.len() > format!("cannot read {}: ", path.display()).len());
        invalid(
            &out,
            args,
            path.to_str().unwrap(),
            &format!("the installation queue {} cannot be used", f.file.display()),
            &why,
            PLACE_NEXT,
        );
    }
    fs::write(&f.file, "invalid toml [").unwrap();
    for args in FORMS {
        same(&f.run(args), &f.typed(args));
        assert_eq!(f.run(args).status.code(), Some(1));
    }
}

#[test]
fn inside_an_agent_session_nothing_reads_the_installation() {
    let f = Fixture::new("session");
    f.install();
    for marker in ["SHIPMASTER_SESSION", "ORQ_SESSION"] {
        for session in ["", "1"] {
            for home in [f.data.to_str().unwrap(), "relative", ""] {
                let before = snapshot(&f.data);
                for args in FORMS {
                    let mut c = f.command(&f.c.root.join("other"), args);
                    c.env(marker, session).env("SHIPMASTER_HOME", home);
                    let out = run(c);
                    usage(&out, args);
                    assert!(!text(&out.stdout).contains(f.data.to_str().unwrap()));
                    assert!(!text(&out.stderr).contains(f.data.to_str().unwrap()));
                }
                let mut c = f.command(
                    &f.c.root.join("other"),
                    &f.typed_args(&["status", "--json"]),
                );
                c.env(marker, session).env("SHIPMASTER_HOME", home);
                assert_eq!(doc(&run(c))["file"], json!(f.file));
                assert_eq!(snapshot(&f.data), before);
            }
        }
    }
}

#[test]
fn wait_prints_its_commands_without_the_file() {
    let f = Fixture::new("wait-text");
    f.install();
    let q = pending_shell_quote(f.file.to_str().unwrap());
    let cwd = f.c.root.join("other");
    for timeout in [None, Some("--timeout=2")] {
        let held = f.hold();
        let mut args = vec!["wait", "p1", "901"];
        if let Some(flag) = timeout {
            args.push(flag);
        }
        let out = f.run(&args);
        assert_eq!(out.status.code(), Some(10), "{out:?}");
        let typed = f.typed(&args);
        let old = text(&typed.stdout).lines().nth(1).unwrap();
        assert!(old.contains(&format!(
            "then run shipmaster wait {q} p1 901 --after-merge"
        )));
        let new = old.replace(&format!("shipmaster wait {q} p1"), "shipmaster wait p1");
        assert_eq!(text(&out.stdout), replace_line(&typed, old, &new));
        drop(held);
    }
    fs::remove_dir_all(&f.folder).unwrap();
    f.journal(&attempt("901", "refused"));
    let args = ["wait", "p1", "901"];
    let out = run(f.command(&cwd, &args));
    assert_eq!(out.status.code(), Some(11), "{out:?}");
    let typed = f.typed(&args);
    assert_eq!(
        text(&out.stdout),
        replace_line(
            &typed,
            &format!("Next: shipmaster pending {q} shows the evidence and what to do"),
            "Next: shipmaster pending shows the evidence and what to do"
        )
    );
    f.journal(&[]);
    let out = f.run(&args);
    assert_eq!(out.status.code(), Some(12), "{out:?}");
    let typed = f.typed(&args);
    let old = format!(
        "Next: read {}/queue.log and {}/logs/p1-901.log, if they exist, for why it did not start, and fix that; then run shipmaster start {q}",
        f.folder.display(),
        f.folder.display()
    );
    let new = format!(
        "Next: read {} and {}, if they exist, for why it did not start, and fix that; then run shipmaster start",
        pending_shell_quote(&f.folder.join("queue.log").display().to_string()),
        pending_shell_quote(&f.folder.join("logs/p1-901.log").display().to_string())
    );
    assert_eq!(text(&out.stdout), replace_line(&typed, &old, &new));
    f.queue_at(&f.file, &["p1 902", "p1 901"], 1);
    let queue = fs::read_to_string(&f.file)
        .unwrap()
        .replace("[projects.p1]", "[projects.p1]\nwip = 1");
    fs::write(&f.file, queue).unwrap();
    let tree = PathBuf::from(format!("{}.orq/item-902", f.c.project.display()));
    f.c.git(&[
        "worktree",
        "add",
        "-b",
        "item/902-w",
        tree.to_str().unwrap(),
    ]);
    f.journal(&attempt("902", "refused"));
    let out = f.run(&args);
    assert_eq!(out.status.code(), Some(12), "{out:?}");
    let typed = f.typed(&args);
    let old = format!(
        "Next: shipmaster status {q} shows what is in progress; if that can start, run shipmaster start {q} ({}/queue.log says why when it does not); if not, finish or clear it first",
        f.folder.display()
    );
    let new = format!(
        "Next: shipmaster status shows what is in progress; if that can start, run shipmaster start ({} says why when it does not); if not, finish or clear it first",
        pending_shell_quote(&f.folder.join("queue.log").display().to_string())
    );
    assert_eq!(text(&out.stdout), replace_line(&typed, &old, &new));
}

#[test]
fn watch_reads_the_installation_queue_with_two_words() {
    let f = Fixture::new("watch");
    f.install();
    let dir = f.folder.join("events/p1-901");
    fs::create_dir_all(&dir).unwrap();
    let events: Vec<Value> = (1..=3).map(|seq| json!({"seq":seq,"at":format!("2026-12-13T10:00:{seq:02}.000Z"),"role":"red","agent":"claude","model":"claude-opus-5-5","kind":if seq == 1 {"session_start"} else {"message"},"summary":"red message","text":"message","truncated":false})).collect();
    fs::write(
        dir.join("1-red.jsonl"),
        events.iter().map(|v| format!("{v}\n")).collect::<String>(),
    )
    .unwrap();
    let before = snapshot(&f.data);
    for flags in [&[][..], &["--json"], &["--follow"], &["--after=2"]] {
        let mut args = vec!["watch", "p1", "901"];
        args.extend(flags);
        ok(&f.equivalent(&f.c.root.join("other"), &args));
    }
    let args = ["watch", "p1", "901", "--limit=2"];
    let out = f.run(&args);
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        replace_line(
            &f.typed(&args),
            &format!(
                "more: shipmaster watch {} p1 901 --after=2",
                f.file.display()
            ),
            "more: shipmaster watch p1 901 --after=2"
        )
    );
    let args = ["watch", "p1", "901", "--after=2"];
    let out = f.run(&args);
    ok(&out);
    assert!(!text(&out.stdout).contains("more:"));
    assert_eq!(snapshot(&f.data), before);
    for args in [
        &["watch", "unknown", "901"][..],
        &["watch", "unknown", "901", "--json"],
    ] {
        same(&f.run(args), &f.typed(args));
        assert_eq!(f.run(args).status.code(), Some(1));
    }
    fs::remove_dir_all(&dir).unwrap();
    let target = f.c.root.join("events-target");
    fs::create_dir(&target).unwrap();
    symlink(&target, &dir).unwrap();
    for args in [
        &["watch", "p1", "901"][..],
        &["watch", "p1", "901", "--json"],
    ] {
        let out = f.run(args);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let typed = f.typed(args);
        let next = format!(
            "check {}: shipmaster writes it during a --queue run and never follows a link there",
            pending_shell_quote(dir.to_str().unwrap())
        );
        if args.contains(&"--json") {
            let mut expected: Value = serde_json::from_slice(&typed.stdout).unwrap();
            let seen: Value = serde_json::from_slice(&out.stdout).unwrap();
            let old = expected["next"].as_str().unwrap().to_owned();
            expected["next"] = json!(next);
            expected["lines"][2] = json!(format!("Next: {next}"));
            expected["text"] = json!(
                expected["text"]
                    .as_str()
                    .unwrap()
                    .replace(&format!("Next: {old}"), &format!("Next: {next}"))
            );
            assert_eq!(seen, expected);
        } else {
            let old = text(&typed.stderr).lines().nth(2).unwrap();
            let expected = text(&typed.stderr).replace(old, &format!("Next: {next}"));
            assert_eq!(text(&out.stderr), expected);
        }
    }
    for args in [
        &["watch", "p1"][..],
        &["watch", "extra", "file", "p1", "901"],
    ] {
        usage(&f.run(args), args);
    }
}

#[test]
fn status_and_pending_print_their_own_commands_without_the_file() {
    let f = Fixture::new("own-commands");
    f.install();
    let mut rows = attempt("901", "refused");
    rows.push(json!({"v":1,"kind":"merged","item":"902","at":"2026-12-10T11:00:00.000Z","pr":13,"head":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","merge_commit":"cccccccccccccccccccccccccccccccccccccccc","branch":"item/902-w","lock":null}));
    f.journal(&rows);
    let out = f.run(&["status"]);
    ok(&out);
    let typed = f.typed(&["status"]);
    ok(&typed);
    assert_eq!(
        text(&out.stdout),
        replace_line(
            &typed,
            &format!(
                "unlisted: 1 done; shipmaster status {} --json lists them",
                f.file.display()
            ),
            "unlisted: 1 done; shipmaster status --json lists them"
        )
    );
    let out = f.run(&["pending"]);
    ok(&out);
    let typed = f.typed(&["pending"]);
    ok(&typed);
    let flag = format!("--queue={}", f.file.display());
    let old_run = text(&typed.stdout)
        .lines()
        .find(|l| l.starts_with("  run: "))
        .unwrap();
    let new_run = old_run.replace(&pending_shell_quote(&flag), "--queue");
    let rewritten = replace_line(&typed, old_run, &new_run);
    assert_eq!(
        text(&out.stdout),
        rewritten.replace(
            &format!(
                "pending: 1 waiting for a person; shipmaster status {} shows the rest",
                f.file.display()
            ),
            "pending: 1 waiting for a person; shipmaster status shows the rest"
        )
    );
    let d = doc(&f.run(&["pending", "--json"]));
    let mut typed = doc(&f.typed(&["pending", "--json"]));
    let command = &mut typed["entries"][0]["command"];
    for arg in command["argv"].as_array_mut().unwrap() {
        if *arg == json!(flag) {
            *arg = json!("--queue");
        }
    }
    command["text"] = json!(
        command["text"]
            .as_str()
            .unwrap()
            .replace(&pending_shell_quote(&flag), "--queue")
    );
    assert_eq!(d, typed);
    assert!(
        d["entries"][0]["command"]["argv"]
            .as_array()
            .unwrap()
            .contains(&json!("--queue"))
    );
    ok(&f.equivalent(&f.c.root.join("other"), &["status", "--json"]));
    fs::create_dir_all(&f.folder).unwrap();
    fs::write(f.folder.join("answers.jsonl"), format!("{}\n", json!({"v":1,"id":"p1/901/refused/green-1","at_row":"2026-12-10T10:05:00.000Z","choice":"hold","at":"2026-12-11T00:00:00.000Z"}))).unwrap();
    let out = f.run(&["pending"]);
    ok(&out);
    let typed = f.typed(&["pending"]);
    ok(&typed);
    assert_eq!(
        text(&out.stdout),
        replace_line(
            &typed,
            &format!(
                "pending: 0 waiting for a person, 1 held by an answer; shipmaster status {} shows the rest",
                f.file.display()
            ),
            "pending: 0 waiting for a person, 1 held by an answer; shipmaster status shows the rest"
        )
    );
    let d = doc(&f.run(&["pending", "--json"]));
    let mut typed = doc(&f.typed(&["pending", "--json"]));
    // Held entries suppress the printed run line but still expose command in JSON.
    let command = &mut typed["entries"][0]["command"];
    for arg in command["argv"].as_array_mut().unwrap() {
        if *arg == json!(flag) {
            *arg = json!("--queue");
        }
    }
    command["text"] = json!(
        command["text"]
            .as_str()
            .unwrap()
            .replace(&pending_shell_quote(&flag), "--queue")
    );
    assert_eq!(d, typed);
}
