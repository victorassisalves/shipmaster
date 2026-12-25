//! Item 163: two queue files beside repositories, with every external service trapped.
#![cfg(unix)]
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::{
        fs::{PermissionsExt, symlink},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!("CARGO_BIN_EXE_shipmaster");
const ONCE: &str =
    "shipmaster queue: done (--once): every child this shipmaster queue started has ended";
const SINCE: &str = "2026-12-06T14:03:07.120Z";
struct Fixture {
    c: Case,
    p1: PathBuf,
    p2: PathBuf,
    a: PathBuf,
    b: PathBuf,
}
impl Fixture {
    fn new(name: &str, a_name: &str) -> Self {
        let c = Case::new(&format!("163-{name}"));
        let f = Self {
            p1: c.root.join("p1"),
            p2: c.root.join("p2"),
            a: c.root.join("qa/a.toml"),
            b: c.root.join("qb/b.toml"),
            c,
        };
        for p in [&f.p1, &f.p2] {
            f.c.init_at(p);
            f.c.write_at(
                p,
                ".shipcraft.toml",
                include_str!("fixtures/shipcraft.toml"),
            );
            for id in ["901", "902", "905"] {
                f.c.write_at(
                    p,
                    &format!("docs/items/item-{id}-w.md"),
                    &format!("# Item {id}: w\n\nLane: mechanical\nArea: a{id}\n"),
                );
            }
            f.c.git_ok(p, &["add", "--all"]);
            f.c.git_ok(p, &["commit", "-m", "items"]);
        }
        for tool in ["gh", "codex", "claude", "shipcraft"] {
            let path = f.c.root.join("bin").join(tool);
            fs::write(
                &path,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' '{tool}' >> {}\nexit 97\n",
                    quote(&f.c.root.join("calls"))
                ),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::create_dir(f.c.root.join("tmp")).unwrap();
        f.queue(&f.a, a_name, &[&format!("{a_name} 901")], false, false);
        f.queue(&f.b, "p1", &["p1 902"], false, false);
        f
    }
    fn queue(&self, file: &Path, p1: &str, entries: &[&str], p2: bool, gate: bool) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut s = format!(
            "[limits]\nwip = 4\n[projects.{p1}]\npath = {}\ncard_gate = {gate}\n",
            json!(self.p1)
        );
        if p2 {
            s.push_str(&format!("[projects.p2]\npath = {}\n", json!(self.p2)));
        }
        s.push_str(&format!("[queue]\nnow = {}\n", json!(entries)));
        fs::write(file, s).unwrap();
    }
    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut c = self.c.clean_command(Path::new(BIN), cwd);
        c.env("PATH", self.c.child_path())
            .env("TMPDIR", self.c.root.join("tmp"))
            .env("LC_ALL", "C")
            .args(args);
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        run(self.command(self.b.parent().unwrap(), args))
    }
    fn once(&self, file: &Path) -> Output {
        self.run(&["queue", file.to_str().unwrap(), "--once"])
    }
    fn status(&self, file: &Path) -> Value {
        let out = self.run(&["status", file.to_str().unwrap(), "--json"]);
        ok(&out);
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn lock(&self) -> PathBuf {
        self.p1.join(".git/orq/queue-project.lock")
    }
    fn hold(&self, file: &Path, project: &str, id: &str) -> File {
        let path = folder(file).join(format!("items/{project}-{id}.lock"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("{}\n",json!({"v":1,"pid":4242,"project":project,"id":id,"areas":format!("a{id}"),"since":SINCE}))).unwrap();
        hold(&path)
    }
    fn background(&self, file: &Path, name: &str, relative: bool) -> Running {
        let mut cmd = self.command(
            file.parent().unwrap(),
            &[
                "queue",
                if relative {
                    "./a.toml"
                } else {
                    file.to_str().unwrap()
                },
            ],
        );
        let out = self.c.root.join(format!("out-{name}"));
        let err = self.c.root.join(format!("err-{name}"));
        let child = cmd
            .stdout(File::create(&out).unwrap())
            .stderr(File::create(&err).unwrap())
            .process_group(0)
            .spawn()
            .unwrap();
        Running {
            child,
            out,
            err,
            ended: false,
        }
    }
    fn a_running(&self, name: &str, relative: bool) -> Running {
        let mut r = self.background(&self.a, "a", relative);
        let line = format!("shipmaster queue: waiting for item locks: {name}/901;");
        r.until(|out| out.lines().any(|l| l.starts_with(&line)));
        r
    }
    fn reason(&self, pid: u32) -> String {
        format!(
            "waits: another shipmaster queue runs this project: {} (pid {pid})",
            self.a.display()
        )
    }
    fn wait_line(&self, pid: u32) -> String {
        format!("shipmaster queue: p1 902 {}", self.reason(pid))
    }
    fn refusal(&self, pid: u32) -> String {
        format!(
            "shipmaster refused: project p1 is planned by another shipmaster queue: {} (pid {pid})\nWhy: {} is held by the shipmaster queue of {}, and one shipmaster queue plans a project at a time; this run would take its item lock and slots in {}\nNext: run the item from that queue, or wait for it to end, or run shipmaster run without --queue\n",
            self.a.display(),
            self.lock().display(),
            self.a.display(),
            folder(&self.b).display()
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                !self.c.root.join("calls").exists(),
                "an external service fake was called"
            );
        }
    }
}
fn folder(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".orq");
    s.into()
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
fn entry<'a>(d: &'a Value, project: &str, id: &str) -> &'a Value {
    d["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["project"] == project && e["item"] == id)
        .unwrap()
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn run(mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            panic!("command timed out: {:?}", child.wait_with_output().unwrap());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
struct Running {
    child: Child,
    out: PathBuf,
    err: PathBuf,
    ended: bool,
}
impl Running {
    fn until(&mut self, condition: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let out = fs::read_to_string(&self.out).unwrap();
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "queue ended: {out}; {}",
                fs::read_to_string(&self.err).unwrap()
            );
            if condition(&out) {
                return;
            }
            assert!(Instant::now() < deadline, "queue timed out: {out}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn stop(&mut self) {
        assert!(
            Command::new("/bin/kill")
                .args(["-TERM", &self.child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                self.ended = true;
                assert_eq!(status.code(), Some(143));
                break;
            }
            assert!(Instant::now() < deadline, "queue did not stop");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(fs::read(&self.err).unwrap().is_empty());
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if !self.ended {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
#[test]
fn two_queue_files_never_start_items_of_one_project_together() {
    let f = Fixture::new("two", "p1");
    let _item = f.hold(&f.a, "p1", "901");
    let a = f.a_running("p1", false);
    let out = f.once(&f.b);
    ok(&out);
    assert_eq!(
        text(&out.stdout),
        format!("{}\n{ONCE}\n", f.wait_line(a.child.id()))
    );
    assert!(!folder(&f.b).join("logs/p1-902.log").exists());
}
#[test]
fn the_lock_names_the_canonical_file_the_project_pid_and_time_and_status_prints_the_wait() {
    let f = Fixture::new("text", "pa");
    let item = f.hold(&f.a, "pa", "901");
    let mut a = f.a_running("pa", true);
    let bytes = fs::read(f.lock()).expect("queue must write its project lock");
    let d: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(d.as_object().unwrap().len(), 5);
    assert_eq!(d["v"], 1);
    assert_eq!(d["file"], json!(f.a.canonicalize().unwrap()));
    assert_eq!(d["project"], "pa");
    assert_eq!(d["pid"], a.child.id());
    let since = d["since"].as_str().unwrap();
    assert_eq!(since.len(), 24);
    assert!(since.ends_with('Z'));
    assert!(File::open(f.lock()).unwrap().try_lock().is_err());
    let d = f.status(&f.b);
    let e = entry(&d, "p1", "902");
    assert_eq!(e["reason"], "other_queue");
    assert_eq!(e["text"], f.reason(a.child.id()));
    assert!(e["holder"].is_null());
    assert!(e["area"].is_null());
    let out = f.run(&["status", f.b.to_str().unwrap()]);
    ok(&out);
    assert!(
        text(&out.stdout)
            .lines()
            .any(|l| l == format!("now p1 902: {}; areas a902", f.reason(a.child.id())))
    );
    for file in [&f.a, &f.c.root.join("qb/../qa/./a.toml")] {
        assert_ne!(entry(&f.status(file), "pa", "901")["reason"], "other_queue");
    }
    let mut cmd = f.command(
        f.b.parent().unwrap(),
        &["wait", f.b.to_str().unwrap(), "p1", "902"],
    );
    cmd.env("SHIPMASTER_POLL_MS", "250");
    let out = run(cmd);
    assert_eq!(out.status.code(), Some(12), "{out:?}");
    assert!(
        text(&out.stdout).starts_with(&format!("p1 902: stopped: {}; ", f.reason(a.child.id())))
    );
    a.stop();
    drop(hold(&f.lock()));
    assert_eq!(fs::read(f.lock()).unwrap(), bytes);
    assert_eq!(entry(&f.status(&f.b), "p1", "902")["reason"], "other_queue");
    drop(item);
    assert_eq!(entry(&f.status(&f.b), "p1", "902")["state"], "can_start");
}
#[test]
fn the_other_files_children_keep_the_project_after_its_queue_ended() {
    let f = Fixture::new("children", "pa");
    f.queue(&f.a, "pa", &[], false, false);
    ok(&f.once(&f.a));
    let bytes = fs::read(f.lock()).expect("the finished queue leaves the lock text");
    let d: Value = serde_json::from_slice(&bytes).unwrap();
    let pid = d["pid"].as_u64().unwrap() as u32;
    let unrelated = f.hold(&f.a, "p1", "903");
    assert_eq!(entry(&f.status(&f.b), "p1", "902")["state"], "can_start");
    let child = f.hold(&f.a, "pa", "901");
    let out = f.once(&f.b);
    ok(&out);
    assert_eq!(text(&out.stdout), format!("{}\n{ONCE}\n", f.wait_line(pid)));
    drop(hold(&f.lock()));
    assert_eq!(fs::read(f.lock()).unwrap(), bytes);
    assert_eq!(entry(&f.status(&f.b), "p1", "902")["reason"], "other_queue");
    drop(child);
    assert_eq!(entry(&f.status(&f.b), "p1", "902")["state"], "can_start");
    let _own = f.hold(&f.b, "p1", "902");
    let out = f.once(&f.b);
    ok(&out);
    assert_eq!(text(&out.stdout), format!("{ONCE}\n"));
    let d: Value = serde_json::from_slice(&fs::read(f.lock()).unwrap()).unwrap();
    assert_eq!(d["file"], json!(f.b));
    assert_eq!(d["project"], "p1");
    drop(unrelated);
}
#[test]
fn only_the_project_another_queue_holds_waits() {
    let f = Fixture::new("separate", "p1");
    f.queue(&f.b, "p1", &["p1 902", "p2 905"], true, false);
    let _a_item = f.hold(&f.a, "p1", "901");
    let mut a = f.a_running("p1", false);
    let d = f.status(&f.b);
    assert_eq!(entry(&d, "p1", "902")["reason"], "other_queue");
    assert_eq!(entry(&d, "p2", "905")["state"], "can_start");
    let _b_item = f.hold(&f.b, "p2", "905");
    let mut b = f.background(&f.b, "b", false);
    b.until(|out| {
        out.lines().any(|l| l == f.wait_line(a.child.id()))
            && out.contains("waiting for item locks: p2/905")
    });
    let p2_lock = f.p2.join(".git/orq/queue-project.lock");
    let d: Value = serde_json::from_slice(&fs::read(&p2_lock).unwrap()).unwrap();
    assert_eq!(d["file"], json!(f.b));
    assert_eq!(d["pid"], b.child.id());
    assert!(File::open(p2_lock).unwrap().try_lock().is_err());
    let d: Value = serde_json::from_slice(&fs::read(f.lock()).unwrap()).unwrap();
    assert_eq!(d["file"], json!(f.a));
    b.stop();
    a.stop();
    fs::remove_file(f.lock()).unwrap();
    let target = f.c.root.join("target");
    fs::write(&target, "keep").unwrap();
    symlink(&target, f.lock()).unwrap();
    let out = f.run(&["status", f.b.to_str().unwrap()]);
    ok(&out);
    assert!(
        text(&out.stdout).contains(&format!(
            "project p1 {}: cannot be read: its queue lock cannot be read:",
            f.p1.display()
        )),
        "{out:?}"
    );
    assert_eq!(
        entry(&f.status(&f.b), "p1", "902")["reason"],
        "project_unread"
    );
    assert_eq!(fs::read(target).unwrap(), b"keep");
}
fn refused(out: &Output, expected: &str) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(text(&out.stderr), expected);
}
fn item_refused(out: &Output, file: &Path, project: &str, id: &str) {
    refused(
        out,
        &format!(
            "shipmaster refused: another shipmaster run holds item {id} of project {project} (pid 4242, since {SINCE})\nWhy: one shipmaster run --queue per item; it holds the item lock {}\nNext: wait for that run to end, or, if pid 4242 is still that shipmaster run (ps -p 4242), stop it with kill -INT 4242 (it stops its session and records the attempt as interrupted), then run shipmaster run again\n",
            folder(file)
                .join(format!("items/{project}-{id}.lock"))
                .display()
        ),
    );
}
#[test]
fn a_run_given_a_queue_file_refuses_a_project_another_queue_holds() {
    let f = Fixture::new("run", "p1");
    let _a_item = f.hold(&f.a, "p1", "901");
    let mut a = f.a_running("p1", false);
    let absolute = format!("--queue={}", f.b.display());
    for (cwd, project, flag) in [
        (f.p1.as_path(), ".", "--queue=../qb/b.toml"),
        (&f.p1, f.p1.to_str().unwrap(), absolute.as_str()),
        (
            f.b.parent().unwrap(),
            f.p1.to_str().unwrap(),
            absolute.as_str(),
        ),
    ] {
        let out = run(f.command(cwd, &["run", project, "902", "--worktree", flag]));
        refused(&out, &f.refusal(a.child.id()));
        assert!(
            !folder(&f.b).exists(),
            "refused run must not make its queue folder"
        );
    }
    let alias = format!("--queue={}", f.c.root.join("qb/../qa/a.toml").display());
    item_refused(
        &f.run(&["run", f.p1.to_str().unwrap(), "901", "--worktree", &alias]),
        &f.a,
        "p1",
        "901",
    );
    let out = f.run(&[
        "run",
        f.p1.to_str().unwrap(),
        "902",
        "--worktree",
        &absolute,
        "--notify=/no/such/program",
    ]);
    refused(&out, &f.refusal(a.child.id()));
    assert!(!folder(&f.b).exists());
    f.queue(&f.b, "p1", &["p1 902"], false, true);
    let out = f.run(&[
        "run",
        f.p1.to_str().unwrap(),
        "902",
        "--worktree",
        &absolute,
    ]);
    refused(&out, &f.refusal(a.child.id()));
    assert!(!folder(&f.b).exists());
    f.queue(&f.b, "p1", &["p1 902"], false, false);
    a.stop();
    let _b_item = f.hold(&f.b, "p1", "902");
    let args = [
        "run",
        f.p1.to_str().unwrap(),
        "902",
        "--worktree",
        &absolute,
    ];
    item_refused(&f.run(&args), &f.b, "p1", "902");
    fs::write(f.lock(), "not json\n").unwrap();
    let holder = hold(&f.lock());
    item_refused(&f.run(&args), &f.b, "p1", "902");
    drop(holder);
    fs::remove_file(f.lock()).unwrap();
    let target = f.c.root.join("target");
    fs::write(&target, "keep").unwrap();
    symlink(&target, f.lock()).unwrap();
    item_refused(&f.run(&args), &f.b, "p1", "902");
    assert_eq!(fs::read(target).unwrap(), b"keep");
}
#[test]
fn inside_an_agent_session_no_queue_takes_a_project_lock() {
    let f = Fixture::new("session", "p1");
    for marker in ["SHIPMASTER_SESSION", "ORQ_SESSION"] {
        for args in [
            &["queue", f.a.to_str().unwrap(), "--once"][..],
            &["start", f.a.to_str().unwrap()],
        ] {
            let mut cmd = f.command(f.a.parent().unwrap(), args);
            cmd.env(marker, "1");
            let out = run(cmd);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(out.stdout.is_empty());
            assert!(text(&out.stderr).starts_with(&format!(
                "shipmaster refused: shipmaster {} does not run inside an agent session",
                args[0]
            )));
            assert!(!f.p1.join(".git/orq").exists());
            assert!(!f.p2.join(".git/orq").exists());
        }
    }
}
