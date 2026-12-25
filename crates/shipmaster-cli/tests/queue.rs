//! Item 030: real CLI, git and locks, with no live hosting or agents.
include!("fixtures/me.rs");

#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use shipmaster_adapter_item_files::QueueFile;
use shipmaster_core::QueueSource;
use std::fs::{self, File, OpenOptions};
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output};
use std::time::{Duration, Instant};
use support::*;
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const ONCE: &str = concat!(
    me!(),
    " queue: done (--once): every child this ",
    me!(),
    " queue started has ended"
);
const MARKER: &str = concat!(
    me!(),
    " refused: ",
    me!(),
    " queue does not run inside an agent session that ",
    me!(),
    " started\nWhy: SHIPMASTER_SESSION or ORQ_SESSION is set, and ",
    me!(),
    " sets both in every agent session it starts; a session must not start the queue or change what it runs\nNext: run ",
    me!(),
    " queue from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run ",
    me!(),
    " queue again\n"
);
struct Fixture {
    c: Case,
    p: PathBuf,
    q: PathBuf,
    d: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let c = Case::new(name);
        for name in ["queues", "tmp", "hold"] {
            fs::create_dir(c.root.join(name)).unwrap();
        }
        let s = Self {
            p: c.root.join("p1"),
            q: c.root.join("queues/q.toml"),
            d: c.root.join("queues/q.toml.orq"),
            c,
        };
        s.fake("shipcraft",r#"n=$(basename "$PWD")
echo $$ > "$d/hold/$n.pid.tmp"
mv "$d/hold/$n.pid.tmp" "$d/hold/$n.pid"
trap 'echo "INT $n" >> "$d/signals"' INT
trap 'echo "TERM $n" >> "$d/signals"' TERM
trap 'echo "HUP $n" >> "$d/signals"' HUP
count=0
while [ -e "$d/hold/$n.hold" ]; do count=$((count+1)); [ "$count" -le 600 ] || exit 98; sleep 0.05; done
exit 97"#);
        for name in ["gh", "codex", "claude"] {
            s.fake(name, "echo \"$0 $*\" >> \"$d/calls\"\nexit 97");
        }
        s
    }
    fn fake(&self, name: &str, body: &str) {
        let p = self.c.root.join("bin").join(name);
        fs::write(
            &p,
            format!("#!/bin/sh\nd={}\n{body}\n", quote(&self.c.root)),
        )
        .unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn project(&self, items: &[(&str, &str)]) {
        self.c.init_at(&self.p);
        for (path, body) in [
            (".shipcraft.toml", include_str!("fixtures/shipcraft.toml")),
            (
                ".shipcraft/briefs/red.md",
                include_str!("fixtures/brief-red.md"),
            ),
            (
                ".shipcraft/briefs/green.md",
                include_str!("fixtures/brief-green.md"),
            ),
            ("README.md", "teh word\n"),
        ] {
            self.c.write_at(&self.p, path, body);
        }
        for (id, area) in items {
            self.c.write_at(
                &self.p,
                &format!("docs/items/item-{id}-w.md"),
                &format!("# Item {id}: w\n\nArea: {area}\n"),
            );
        }
        self.c.git_ok(&self.p, &["add", "--all"]);
        self.c.git_ok(&self.p, &["commit", "-m", "baseline"]);
    }
    fn queue(&self, ids: &[&str]) {
        fs::write(
            &self.q,
            format!(
                "[projects.p1]\npath = {}\n[queue]\nnow = {}\n",
                json!(self.p),
                json!(ids.iter().map(|i| format!("p1 {i}")).collect::<Vec<_>>())
            ),
        )
        .unwrap();
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = self
            .c
            .clean_command(Path::new(BIN), self.q.parent().unwrap());
        cmd.env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                self.c.root.join("bin").display(),
                self.c.root.join("tools").display()
            ),
        )
        .env("TMPDIR", self.c.root.join("tmp"))
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .arg("queue")
        .args(args);
        for key in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "GH_HOST",
            "GH_REPO",
            "GH_CONFIG_DIR",
        ] {
            cmd.env_remove(key);
        }
        cmd
    }
    fn run(&self, once: bool) -> Output {
        let mut cmd = self.command(&[self.q.to_str().unwrap()]);
        if once {
            cmd.arg("--once");
        }
        cmd.output().unwrap()
    }
    fn spawned(&self, tag: &str) -> Running {
        let out = self.c.root.join(format!("out-{tag}"));
        let err = self.c.root.join(format!("err-{tag}"));
        let child = self
            .command(&[self.q.to_str().unwrap()])
            .process_group(0)
            .stdout(File::create(&out).unwrap())
            .stderr(File::create(&err).unwrap())
            .spawn()
            .unwrap();
        Running { child, out, err }
    }
    fn hold_item(&self, area: &str) -> File {
        fs::create_dir_all(self.d.join("items")).unwrap();
        let p = self.d.join("items/p1-950.lock");
        fs::write(&p,format!("{}\n",json!({"v":1,"pid":4242,"project":"p1","id":"950","areas":area,"since":"2026-12-06T14:03:07.120Z"}))).unwrap();
        hold(&p)
    }
    fn idle(&self) -> String {
        format!(
            "{me} queue: done: no child runs, no item lock is held, and nothing in Now can start that this {me} queue has not started already; {me} status {} says why the others wait",
            self.q.display(),
            me = me!()
        )
    }
    fn log(&self, i: &str) -> PathBuf {
        self.d.join(format!("logs/p1-{i}.log"))
    }
    fn start(&self, i: &str, pid: u32) -> String {
        format!(
            "{me} queue: started p1 {i} (fresh), pid {pid}, log {}",
            self.log(i).display(),
            me = me!()
        )
    }
    fn end(&self, i: &str, pid: u32) -> String {
        format!(
            "{me} queue: p1 {i} ended with exit 1, pid {pid}, log {}",
            self.log(i).display(),
            me = me!()
        )
    }
    fn no_children(&self) {
        assert!(
            fs::read_dir(self.c.root.join("hold"))
                .unwrap()
                .next()
                .is_none()
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                !self.c.root.join("calls").exists(),
                "a live-facing fake was called"
            );
        }
    }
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
fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}
fn pid(line: &str) -> u32 {
    line.split(", pid ")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}
fn alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-s", "0", "--", &pid.to_string()])
        .output()
        .unwrap()
        .status
        .success()
}
fn kill_group(pid: u32, signal: &str) {
    let _ = Command::new("/bin/kill")
        .args(["-s", signal, "--", &format!("-{pid}")])
        .output();
}
fn kill_if_group(pid: u32) {
    let Ok(out) = Command::new("/bin/ps")
        .args(["-o", "pgid=", "-p", &pid.to_string()])
        .output()
    else {
        eprintln!("cleanup could not inspect process group of {pid}");
        return;
    };
    if String::from_utf8_lossy(&out.stdout).trim() == pid.to_string() {
        kill_group(pid, "KILL");
    }
}
struct Running {
    child: Child,
    out: PathBuf,
    err: PathBuf,
}
impl Running {
    fn lines(&self) -> Vec<String> {
        lines(&self.out)
    }
    fn until(&mut self, what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if check() {
                return;
            }
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "queue exited before {what}: {:?}; stderr {}",
                self.lines(),
                fs::read_to_string(&self.err).unwrap()
            );
            assert!(
                Instant::now() < deadline,
                "timeout {what}: {:?}; stderr {}",
                self.lines(),
                fs::read_to_string(&self.err).unwrap()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    fn ended(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s;
            }
            assert!(
                Instant::now() < deadline,
                "queue did not exit: {:?}",
                self.lines()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if self.child.try_wait().is_ok_and(|status| status.is_none()) {
            kill_group(self.child.id(), "KILL");
        }
        for l in self
            .lines()
            .iter()
            .filter(|l| l.starts_with(concat!(me!(), " queue: started ")))
        {
            kill_if_group(pid(l));
        }
        let _ = self.child.wait();
    }
}
fn refused(out: &Output, want: &str) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty());
    assert_eq!(text(&out.stderr), want);
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
#[test] // 16
fn usage_is_queue_specific_repeated_once_is_allowed_and_other_usage_is_unchanged() {
    let f = Fixture::new("030-usage");
    for args in [
        vec![],
        vec!["a", "b"],
        vec!["--bogus", f.q.to_str().unwrap()],
        vec![f.q.to_str().unwrap(), "-o"],
    ] {
        let out = f.command(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            text(&out.stderr),
            concat!(me!(), ": usage: ", me!(), " queue <file> [--once]\n")
        );
    }
    f.project(&[]);
    f.queue(&[]);
    let out = f
        .command(&[f.q.to_str().unwrap(), "--once", "--once"])
        .output()
        .unwrap();
    ok(&out);
    assert_eq!(text(&out.stdout), format!("{ONCE}\n"));
    let out =
        f.c.clean_command(Path::new(BIN), f.q.parent().unwrap())
            .env_remove("ORQ_SESSION")
            .env_remove("SHIPMASTER_SESSION")
            .arg("frobnicate")
            .output()
            .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        text(&out.stderr),
        concat!(
            me!(),
            ": usage: ",
            me!(),
            " run <project> <item> [--dry-run] | ",
            me!(),
            " --version\n"
        )
    );
}
#[test] // 17
fn session_marker_including_empty_refuses_before_reading_or_creating_anything() {
    let f = Fixture::new("030-marker");
    f.project(&[("901", "a")]);
    f.queue(&["901"]);
    let missing = f.q.with_file_name("none.toml");
    for marker in ["x", ""] {
        for args in [
            vec![f.q.to_str().unwrap()],
            vec![f.q.to_str().unwrap(), "--once"],
            vec![missing.to_str().unwrap()],
        ] {
            let out = f
                .command(&args)
                .env("ORQ_SESSION", marker)
                .output()
                .unwrap();
            refused(&out, MARKER);
            assert!(!f.d.exists());
            f.no_children();
        }
    }
}
#[test] // 18
fn invalid_and_missing_files_print_the_queue_reader_refusal_unchanged() {
    let f = Fixture::new("030-invalid");
    f.project(&[("901", "a")]);
    f.queue(&["901"]);
    let mut body = fs::read_to_string(&f.q).unwrap();
    body.push_str("[limits]\nsessions = 3\n");
    fs::write(&f.q, body).unwrap();
    for path in [&f.q, &f.q.with_file_name("none.toml")] {
        let want = format!("{}\n", QueueFile::new().read(path).unwrap_err().refusal());
        refused(
            &f.command(&[path.to_str().unwrap()]).output().unwrap(),
            &want,
        );
        assert!(!f.d.exists());
        f.no_children();
    }
}
#[test] // 19
fn queue_files_inside_a_project_or_its_worktree_folder_refuse_without_writes() {
    let f = Fixture::new("030-location");
    f.project(&[("901", "a")]);
    let worktrees = f.c.root.join("p1.orq");
    fs::create_dir(&worktrees).unwrap();
    for (path, project) in [
        (f.p.join("q.toml"), ".".into()),
        (worktrees.join("q.toml"), f.p.to_str().unwrap().to_owned()),
    ] {
        fs::write(
            &path,
            format!(
                "[projects.p1]\npath = {}\n[queue]\nnow = [\"p1 901\"]\n",
                json!(project)
            ),
        )
        .unwrap();
        let want = format!("{}\n", QueueFile::new().read(&path).unwrap_err().refusal());
        refused(
            &f.command(&[path.to_str().unwrap()]).output().unwrap(),
            &want,
        );
        let mut d = path.into_os_string();
        d.push(".orq");
        assert!(!Path::new(&d).exists());
        f.no_children();
    }
}
#[test] // 20
fn concurrent_queue_refuses_with_holder_pid_and_since_while_first_waits_for_item_locks() {
    let f = Fixture::new("030-exclusive");
    f.project(&[]);
    f.queue(&[]);
    let _held = f.hold_item("*");
    let mut q = f.spawned("1");
    let want = format!(
        "{me} queue: waiting for item locks: p1/950; {me} status {} shows their holders",
        f.q.display(),
        me = me!()
    );
    let out = q.out.clone();
    q.until("waiting for item locks", || lines(&out) == [want.clone()]);
    let holder: Value = serde_json::from_slice(&fs::read(f.d.join("queue.lock")).unwrap()).unwrap();
    assert_eq!(holder["pid"], q.child.id());
    let n = q.child.id();
    let since = holder["since"].as_str().unwrap();
    let want_refusal = format!(
        "{me} refused: another {me} queue runs on {} (pid {n}, since {since})\nWhy: one {me} queue per queue file; it holds {}/queue.lock\nNext: wait for it to end, or, if pid {n} is still that {me} queue (ps -p {n}), stop it with kill -INT {n} (its children keep running), then run {me} queue again\n",
        f.q.display(),
        f.d.display(),
        me = me!()
    );
    for once in [false, true] {
        refused(&f.run(once), &want_refusal);
    }
    assert!(q.child.try_wait().unwrap().is_none());
    assert_eq!(q.lines(), [want]);
}
#[test] // 21
fn held_ids_outside_now_and_unreadable_projects_block_fresh_cli_starts() {
    let f = Fixture::new("030-extras");
    f.project(&[("901", "a")]);
    f.queue(&["901"]);
    {
        let _held = f.hold_item("a");
        let out = f.run(true);
        ok(&out);
        assert_eq!(
            text(&out.stdout),
            format!(
                "{me} queue: p1 901 waits: shares area a with item 950\n{ONCE}\n",
                me = me!()
            )
        );
        assert!(!f.d.join("logs").exists());
        f.no_children();
    }
    let f = Fixture::new("030-unread");
    f.project(&[("901", "a")]);
    let p2 = f.c.root.join("p2");
    fs::create_dir(&p2).unwrap();
    fs::write(
        &f.q,
        format!(
            "[projects.p1]\npath = {}\n[projects.p2]\npath = {}\n[queue]\nnow = [\"p1 901\"]\n",
            json!(f.p),
            json!(p2)
        ),
    )
    .unwrap();
    let out = f.run(true);
    ok(&out);
    let ls: Vec<_> = text(&out.stdout).lines().map(str::to_owned).collect();
    assert_eq!(ls.len(), 2);
    assert!(ls[0].starts_with(concat!(
        me!(),
        " queue: project p2 cannot be read: git rev-parse failed: "
    )));
    assert!(ls[0].ends_with("; nothing fresh starts while it cannot"));
    assert_eq!(ls[1], ONCE);
    assert!(!f.d.join("logs").exists());
    f.no_children();
    assert!(fs::read_dir(p2).unwrap().next().is_none());
}
#[test] // 22
fn real_child_runs_once_per_queue_process_and_appends_to_private_logs() {
    let f = Fixture::new("030-real-child");
    f.project(&[("901", "a")]);
    f.queue(&["901"]);
    let mut previous = String::new();
    for tag in ["1", "2"] {
        let mut q = f.spawned(tag);
        assert_eq!(q.ended().code(), Some(0));
        assert_eq!(fs::read_to_string(&q.err).unwrap(), "");
        let ls = q.lines();
        assert_eq!(ls.len(), 3);
        let n = pid(&ls[0]);
        assert_eq!(ls, [f.start("901", n), f.end("901", n), f.idle()]);
        assert!(f.c.root.join("hold/item-901.pid").exists());
        let log = fs::read_to_string(f.log("901")).unwrap();
        assert!(log.starts_with(&previous));
        assert_eq!(
            log.lines()
                .filter(|l| l.starts_with(concat!(me!(), " queue: starting ")))
                .count(),
            tag.parse::<usize>().unwrap()
        );
        let exe = fs::canonicalize(BIN).unwrap();
        assert_eq!(
            log.lines().next().unwrap(),
            format!(
                "{me} queue: starting {} run {} 901 --worktree --queue={}",
                exe.display(),
                f.p.display(),
                f.q.display(),
                me = me!()
            )
        );
        assert_eq!(
            log.lines().last().unwrap(),
            format!("{me} queue: pid {n} ended with exit 1", me = me!())
        );
        for (path, mode) in [(f.log("901"), 0o600), (f.d.join("logs"), 0o700)] {
            assert_eq!(
                fs::metadata(path).unwrap().permissions().mode() & 0o777,
                mode
            );
        }
        drop(hold(&f.d.join("items/p1-901.lock")));
        previous = log;
    }
}
#[test] // 23
fn two_children_survive_invalid_file_and_queue_group_interrupt_without_starting_third() {
    let f = Fixture::new("030-interrupt");
    f.project(&[("901", "a"), ("902", "b"), ("903", "c")]);
    f.queue(&["901", "902", "903"]);
    for i in ["901", "902", "903"] {
        fs::write(f.c.root.join(format!("hold/item-{i}.hold")), "").unwrap();
    }
    let mut q = f.spawned("1");
    q.until("two child sessions", || {
        f.c.root.join("hold/item-901.pid").exists() && f.c.root.join("hold/item-902.pid").exists()
    });
    let ls = q.lines();
    assert_eq!(ls.len(), 2);
    let (n1, n2) = (pid(&ls[0]), pid(&ls[1]));
    assert_eq!(ls, [f.start("901", n1), f.start("902", n2)]);
    let temp = f.q.with_file_name("q.tmp");
    fs::write(&temp, "[queue\n").unwrap();
    fs::rename(temp, &f.q).unwrap();
    fs::remove_file(f.c.root.join("hold/item-901.hold")).unwrap();
    let out = q.out.clone();
    q.until("one end and one invalid-file notice", || {
        let ls = lines(&out);
        ls.len() == 7 && ls.contains(&f.end("901", n1))
    });
    let ls = q.lines();
    assert_eq!(&ls[..2], &[f.start("901", n1), f.start("902", n2)]);
    let refused = QueueFile::new().read(&f.q).unwrap_err();
    let refusal = refused.refusal().text();
    let notice = |n| {
        let mut v = vec![format!(
            "{me} queue: {} cannot be used now; nothing new starts until it reads again; children still running: {n}",
            f.q.display(),
            me = me!()
        )];
        v.extend(refusal.lines().map(str::to_owned));
        v
    };
    let mut first = vec![f.end("901", n1)];
    first.extend(notice(1));
    let mut second = notice(2);
    second.push(f.end("901", n1));
    assert!(ls[2..] == first || ls[2..] == second, "{ls:?}");
    let fake_pid: u32 = fs::read_to_string(f.c.root.join("hold/item-902.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(alive(n2) && alive(fake_pid));
    assert!(!f.c.root.join("hold/item-903.pid").exists());
    kill_group(q.child.id(), "INT");
    assert_eq!(q.ended().code(), Some(130));
    assert!(alive(n2) && alive(fake_pid));
    assert!(!f.c.root.join("signals").exists());
    let mut stopped = ls;
    stopped.push(format!(
        "{me} queue: p1 902 keeps running, pid {n2}, log {}",
        f.log("902").display(),
        me = me!()
    ));
    stopped.push(format!("{me} queue: stopped by SIGINT; it starts nothing more and sends no signal to a child; children this {me} queue started still running: 1; {me} status {} shows what still runs", f.q.display(), me = me!()));
    assert_eq!(q.lines(), stopped);
    fs::remove_file(f.c.root.join("hold/item-902.hold")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while alive(n2) {
        assert!(Instant::now() < deadline, "orphan child did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!f.c.root.join("hold/item-903.pid").exists());
}
