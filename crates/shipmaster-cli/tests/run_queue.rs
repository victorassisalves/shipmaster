//! Item 026: real binary, OS slots and groups; external tools are isolated fakes.
include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use support::*;
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const POLL: Duration = Duration::from_millis(50);
const USAGE: &str = concat!(
    me!(),
    ": usage: ",
    me!(),
    " run <project> <item> [--dry-run] | ",
    me!(),
    " --version\n"
);
const BRANCH: &str = "item/901-readme-word";
const H: &str = "68d2538787714139583150e290eeaac5d4742506";
const D: &str = "d3ac435cd63faaaccdb3a882b31492ddcb140be8";
struct QueueCase {
    c: Case,
    p1: PathBuf,
    p2: PathBuf,
    q: PathBuf,
    folder: PathBuf,
}
impl QueueCase {
    fn new(name: &str, sessions: u32, runners: u32) -> Self {
        let c = Case::new(name);
        let p1 = c.root.join("p1");
        let p2 = c.root.join("p2");
        fs::create_dir(c.root.join("queues")).unwrap();
        fs::create_dir(c.root.join("tmp")).unwrap();
        let q = c.root.join("queues/q.toml");
        let folder = c.root.join("queues/q.toml.orq");
        let s = Self {
            c,
            p1,
            p2,
            q,
            folder,
        };
        s.project(&s.p1);
        s.project(&s.p2);
        s.queue(sessions, runners, &[("p1", &s.p1), ("p2", &s.p2)]);
        s.fakes();
        s
    }
    fn project(&self, p: &Path) {
        self.c.init_at(p);
        for (name, content) in [
            (".shipcraft.toml", include_str!("fixtures/shipcraft.toml")),
            (
                "docs/items/item-901-readme-word.md",
                include_str!("fixtures/item-901-readme-word.md"),
            ),
            (
                ".shipcraft/briefs/red.md",
                include_str!("fixtures/brief-red.md"),
            ),
            (
                ".shipcraft/briefs/green.md",
                include_str!("fixtures/brief-green.md"),
            ),
            ("README.md", "teh word\n"),
            (".gitignore", "ignored/\n"),
        ] {
            self.c.write_at(p, name, content);
        }
        self.c.git_ok(p, &["add", "--all"]);
        self.c.git_ok(p, &["commit", "-m", "baseline"]);
    }
    fn queue(&self, sessions: u32, runners: u32, projects: &[(&str, &Path)]) {
        let mut data = format!("[limits]\nsessions = {sessions}\nrunners = {runners}\n");
        for (name, path) in projects {
            data.push_str(&format!(
                "[projects.{name}]\npath = {}\n",
                serde_json::to_string(path.to_str().unwrap()).unwrap()
            ));
        }
        fs::write(&self.q, data).unwrap();
    }
    fn flag(&self) -> String {
        format!("--queue={}", self.q.display())
    }
    fn command(&self, p: &Path, item: &str) -> Command {
        let mut cmd = self.c.clean_command(Path::new(BIN), p);
        cmd.env(
            "PATH",
            format!(
                "{}:{}",
                self.c.root.join("bin").display(),
                self.c.root.join("tools").display()
            ),
        )
        .env("TMPDIR", self.c.root.join("tmp"))
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .args(["run", p.to_str().unwrap(), item]);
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
    fn output(&self, p: &Path, item: &str, flags: &[&str]) -> Output {
        self.command(p, item).args(flags).output().unwrap()
    }
    fn script(&self, name: &str, body: &str) {
        let path = self.c.root.join("bin").join(name);
        // Both main checkouts and the one worktree created by these tests are allowed.
        let prefix = format!(
            r#"#!/bin/sh
root={}
project=$(git rev-parse --show-toplevel) || exit 97
case "$project" in "$root/p1"|"$root/p2"|"$root/p1.orq/item-901") ;; *) exit 97;; esac
n=${{project##*/}}
calls="$root/calls-$n"
/bin/mkdir -p "$calls" || exit 97
printf '%s\n' "$@" >> "$calls/{}.calls"
"#,
            quote(&self.c.root),
            name
        );
        fs::write(&path, format!("{prefix}{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn hold_script(pr: bool) -> &'static str {
        if pr {
            r#"printf '%s\n' "$$" > "$root/pid-pr-$n"
printf 'pr-start %s\n' "$n" >> "$root/events"
i=0
while [ -f "$root/hold-pr-$n" ]; do
 [ "$i" -lt 1200 ] || exit 97
 /bin/sleep 0.05; i=$((i+1))
done
printf 'pr-end %s\n' "$n" >> "$root/events"
"#
        } else {
            r#"printf '%s\n' "$$" > "$root/pid-$n"
printf 'start %s\n' "$n" >> "$root/events"
i=0
while [ -f "$root/hold-$n" ]; do
 [ "$i" -lt 1200 ] || exit 97
 /bin/sleep 0.05; i=$((i+1))
done
"#
        }
    }
    fn fakes(&self) {
        self.script("codex", "exit 97");
        self.script(
            "claude",
            &format!(
                r#"case "$*" in *'You are the MECHANICAL session.'*) ;; *) exit 97;; esac
{}
printf 'the word\n' > README.md
git add --all || exit 97
git commit -q -m 'docs: fix a word in the README' || exit 97
printf 'end %s\n' "$n" >> "$root/events"
/bin/cat {}
"#,
                Self::hold_script(false),
                quote(&fixture("claude-green-result.json"))
            ),
        );
        self.script(
            "shipcraft",
            &format!(
                r#"case "$1" in
status) /bin/cat {} ;;
pr)
 [ "$#" = 5 ] && [ "$2" = --title ] && [ "$4" = --body ] || exit 97
 case "$5" in /*) ;; *) exit 97;; esac
 case "$5" in "$project"/*) exit 97;; esac
 [ -f "$5" ] || exit 97
 /bin/cp "$5" "$calls/pr-body.txt" || exit 97
 {}
 /bin/cat {} ;;
*) exit 97;;
esac
"#,
                quote(&fixture("status.txt")),
                Self::hold_script(true),
                quote(&fixture("shipcraft-pr-approve.txt"))
            ),
        );
        self.script(
            "gh",
            &format!(
                r#"head=$(git rev-parse HEAD) || exit 97
case "$1:$2" in
pr:view)
 [ "$#" = 5 ] && [ "$4" = --json ] && [ "$5" = number,state,headRefOid,mergeCommit,url ] || exit 97
 printf 'view\n' >> "$calls/gh.views"
 count=$(( $(/usr/bin/wc -l < "$calls/gh.views") ))
 case "$count" in
  1) [ "$3" = '{BRANCH}' ] || exit 97; /usr/bin/sed "s/{H}/$head/g" {} ;;
  2) [ "$3" = 13 ] || exit 97; /usr/bin/sed "s/{H}/$head/g" {} ;;
  *) exit 97;;
 esac ;;
api:*)
 [ "$#" = 2 ] && [ "$2" = "repos/{{owner}}/{{repo}}/commits/$head/status?per_page=100" ] || exit 97
 /usr/bin/sed "s/{H}/$head/g;s/{D}/$head/g" {} ;;
*) exit 97;;
esac
"#,
                quote(&fixture("pr-view-13-open-made.json")),
                quote(&fixture("pr-view-13-merged.json")),
                quote(&fixture("status-68d2538-success.json"))
            ),
        );
    }
    fn wl(&self, kind: &str, limit: u32) -> String {
        format!(
            "{me}: no free {kind} slot in {} (limit {limit}); {me} run waits and tries again every 5 s",
            self.q.display(),
            me = me!()
        )
    }
    fn hold(&self, name: &str) {
        fs::write(self.c.root.join(format!("hold-{name}")), "").unwrap();
    }
    fn release(&self, name: &str) {
        fs::remove_file(self.c.root.join(format!("hold-{name}"))).unwrap();
    }
    fn events(&self) -> String {
        read(&self.c.root.join("events"))
    }
    fn no_run(&self, p: &Path) {
        assert!(!p.join(".git/orq").exists());
        assert!(
            !self
                .c
                .root
                .join(format!(
                    "calls-{}",
                    p.file_name().unwrap().to_str().unwrap()
                ))
                .exists()
        );
    }
    fn slot_files(&self) -> Vec<PathBuf> {
        let mut paths: Vec<_> = fs::read_dir(&self.folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                let n = p.file_name().unwrap().to_str().unwrap();
                ["session-", "runner-"].iter().any(|prefix| {
                    n.strip_prefix(prefix)
                        .and_then(|v| v.strip_suffix(".lock"))
                        .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                })
            })
            .collect();
        paths.sort();
        paths
    }
    fn slots_empty(&self) {
        let files = self.slot_files();
        assert!(!files.is_empty());
        for p in files {
            assert_eq!(fs::read(&p).unwrap(), b"", "{}", p.display());
        }
    }
    fn held_slot(&self) -> (File, Vec<u8>) {
        fs::create_dir_all(&self.folder).unwrap();
        let bytes = b"{\"v\":1,\"pid\":4242,\"session_dir\":\"/x/.git\"}\n".to_vec();
        let path = self.folder.join("session-1.lock");
        fs::write(&path, &bytes).unwrap();
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap();
        f.try_lock().unwrap();
        (f, bytes)
    }
}
fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default()
}
fn kill(signal: &str, pid: &str) -> bool {
    Command::new("/bin/kill")
        .args(["-s", signal, "--", pid])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}
struct Run<'a> {
    q: &'a QueueCase,
    child: Child,
    out: PathBuf,
    err: PathBuf,
    reaped: bool,
    name: String,
}
impl<'a> Run<'a> {
    fn start(q: &'a QueueCase, p: &Path, flags: &[&str], name: &str) -> Self {
        let out = q.c.root.join(format!("stdout-{name}"));
        let err = q.c.root.join(format!("stderr-{name}"));
        let child = q
            .command(p, "901")
            .args(flags)
            .stdout(File::create(&out).unwrap())
            .stderr(File::create(&err).unwrap())
            .process_group(0)
            .spawn()
            .unwrap();
        Self {
            q,
            child,
            out,
            err,
            reaped: false,
            name: name.into(),
        }
    }
    fn stdout(&self) -> String {
        read(&self.out)
    }
    fn diagnostic(&self) -> String {
        format!("stdout:\n{}\nstderr:\n{}", self.stdout(), read(&self.err))
    }
    fn running(&mut self, label: &str) {
        if let Some(status) = self.child.try_wait().unwrap() {
            self.reaped = true;
            panic!(
                "{label}: {me} exited early {status}: {}",
                self.diagnostic(),
                me = me!()
            );
        }
    }
    fn once(&mut self, label: &str, condition: impl Fn() -> bool) {
        self.within(label, Duration::from_secs(30), condition);
    }
    fn within(&mut self, label: &str, timeout: Duration, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + timeout;
        loop {
            self.running(label);
            if condition() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{label}: deadline: {}",
                self.diagnostic()
            );
            thread::sleep(POLL);
        }
    }
    fn line(&mut self, line: &str) {
        let path = self.out.clone();
        self.once(line, || read(&path).lines().any(|l| l == line));
    }
    fn event(&mut self, event: &str) {
        let path = self.q.c.root.join("events");
        self.once(event, || read(&path).lines().any(|l| l == event));
    }
    fn finish(&mut self, code: Option<i32>, seconds: u64) {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                self.reaped = true;
                assert_eq!(status.code(), code, "{}", self.diagnostic());
                break;
            }
            assert!(
                Instant::now() < deadline,
                "exit deadline: {}",
                self.diagnostic()
            );
            thread::sleep(POLL);
        }
        if code == Some(0) {
            assert!(read(&self.err).is_empty(), "{}", self.diagnostic());
            assert_eq!(
                self.stdout().lines().last(),
                Some(concat!(me!(), ": done: item 901"))
            );
        }
    }
    fn signal(&mut self, signal: &str) {
        self.running(signal);
        assert!(kill(signal, &self.child.id().to_string()));
    }
}
impl Drop for Run<'_> {
    fn drop(&mut self) {
        // The agent has its own group; shipcraft pr inherits the orq group.
        let path = self.q.c.root.join(format!("pid-{}", self.name));
        if let Ok(pid) = read(&path).trim().parse::<u32>() {
            kill("KILL", &format!("-{pid}"));
        }
        // Even an already reaped orq may have left a fake shipcraft child in its group.
        kill("KILL", &format!("-{}", self.child.id()));
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
fn exact(out: &Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert_eq!(text(&out.stdout), stdout);
    assert_eq!(text(&out.stderr), stderr);
}
fn wait_lines(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|l| l.starts_with(concat!(me!(), ": no free ")) && l.contains(" slot in "))
        .collect()
}
fn window<'a>(out: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let lines: Vec<_> = out.lines().collect();
    let begin = lines
        .iter()
        .position(|l| l.starts_with(start))
        .expect("window start");
    let finish = lines[begin + 1..]
        .iter()
        .position(|l| l.starts_with(end))
        .expect("window end")
        + begin
        + 1;
    lines[begin + 1..finish]
        .iter()
        .copied()
        .filter(|l| l.starts_with(concat!(me!(), ": no free ")) && l.contains(" slot in "))
        .collect()
}
fn green_waits(out: &str) -> Vec<&str> {
    window(
        out,
        concat!(me!(), ": green started: claude"),
        concat!(me!(), ": green ended: exit 0"),
    )
}
fn paired(events: &str, pr_only: bool) {
    let lines: Vec<_> = events
        .lines()
        .filter(|l| !pr_only || l.starts_with("pr-"))
        .collect();
    assert!(!lines.is_empty());
    assert_eq!(lines.len() % 2, 0);
    for pair in lines.as_chunks::<2>().0 {
        let (kind, name) = pair[0].split_once(' ').unwrap();
        let end = match kind {
            "start" => "end",
            "pr-start" => "pr-end",
            _ => panic!("unexpected event {}", pair[0]),
        };
        assert_eq!(pair[1], format!("{end} {name}"), "{events}");
    }
}
fn holder(path: &Path, pid: u32, dir: &Path) {
    let bytes = fs::read(path).unwrap();
    assert!(bytes.ends_with(b"\n") && !bytes.ends_with(b"\n\n"));
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"v":1, "pid":pid, "session_dir":dir})
    );
}

#[test] // AC 13 control
fn usage_rejects_empty_duplicate_and_non_id_queue_arguments_even_for_dry_run() {
    let q = QueueCase::new("queue-usage", 1, 1);
    let flag = q.flag();
    for flags in [vec!["--queue="], vec![flag.as_str(), flag.as_str()]] {
        exact(&q.output(&q.p1, "901", &flags), 2, "", USAGE);
    }
    let missing = q.c.root.join("shipmaster-home/queue/queue.toml");
    exact(
        &q.output(&q.p1, "901", &["--queue"]),
        1,
        "",
        &format!(
            "shipmaster refused: shipmaster run --queue finds no installation queue\nWhy: --queue with no value names the installation queue, {}, and it does not exist\nNext: give the queue file's path with --queue=<file>, or run the item without --queue\n",
            missing.display()
        ),
    );
    for item in [
        "docs/items/item-901-readme-word.md",
        "901.md",
        "Abc",
        "_1",
        &"1".repeat(41),
    ] {
        for flags in [
            vec![flag.as_str()],
            vec![flag.as_str(), "--dry-run"],
            vec!["--queue"],
            vec!["--queue", "--dry-run"],
        ] {
            exact(&q.output(&q.p1, item, &flags), 2, "", USAGE);
        }
    }
    q.no_run(&q.p1);
    assert!(!q.folder.exists());
}
#[test] // AC 14
fn dry_run_with_queue_is_byte_for_byte_the_same_and_reads_no_queue() {
    let q = QueueCase::new("queue-dry", 1, 1);
    let missing = q.c.root.join("missing.toml");
    let normal = q.output(&q.p1, "901", &["--dry-run"]);
    assert_eq!(normal.status.code(), Some(0));
    let queued = q.output(
        &q.p1,
        "901",
        &["--dry-run", &format!("--queue={}", missing.display())],
    );
    exact(&queued, 0, text(&normal.stdout), text(&normal.stderr));
    assert!(!q.c.root.join("missing.toml.orq").exists());
}
#[test] // AC 15
fn unusable_queue_is_refused_before_notify_or_run_side_effects() {
    let q = QueueCase::new("queue-file", 1, 1);
    let missing = q.c.root.join("missing.toml");
    let f = missing.display();
    let flag = format!("--queue={f}");
    for flags in [
        vec![flag.as_str()],
        vec![flag.as_str(), "--notify=/nonexistent"],
    ] {
        exact(
            &q.output(&q.p1, "901", &flags),
            1,
            "",
            &format!(
                "{me} refused: queue file {f} cannot be read\nWhy: {f} does not exist\nNext: give {me} the path of a queue file it can read\n",
                me = me!()
            ),
        );
    }
    q.queue(3, 1, &[("p1", &q.p1)]);
    exact(
        &q.output(&q.p1, "901", &[&q.flag()]),
        1,
        "",
        &format!(
            "{me} refused: queue file {} is not valid\nWhy: limits.sessions is 3; it must be from 1 to 2\nNext: fix the queue file and run again\n",
            q.q.display(),
            me = me!()
        ),
    );
    q.no_run(&q.p1);
    assert!(!q.folder.exists());
    assert!(!q.c.root.join("missing.toml.orq").exists());
}
#[test] // AC 16
fn project_must_be_listed_before_slot_folder_is_created() {
    let q = QueueCase::new("queue-unlisted", 1, 1);
    q.queue(1, 1, &[("p2", &q.p2)]);
    let p = q.p1.display();
    let f = q.q.display();
    exact(
        &q.output(&q.p1, "901", &[&q.flag()]),
        1,
        "",
        &format!(
            "{me} refused: project {p} is not listed in queue file {f}\nWhy: {me} run --queue takes its slots for a project of the queue file, and no project in {f} has the path {p}\nNext: add the project to [projects] in {f}, or run {me} run without --queue\n",
            me = me!()
        ),
    );
    q.no_run(&q.p1);
    assert!(!q.folder.exists());
}
#[test] // AC 17
fn two_sessions_never_overlap_and_second_waits_once_across_polls() {
    let q = QueueCase::new("queue-sessions", 1, 1);
    q.hold("p1");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &[&flag], "p1");
    a.event("start p1");
    let mut b = Run::start(&q, &q.p2, &[&flag], "p2");
    b.line(&q.wl("session", 1));
    holder(
        &q.folder.join("session-1.lock"),
        a.child.id(),
        &q.p1.join(".git"),
    );
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until {
        a.running("held session");
        b.running("session wait");
        thread::sleep(POLL);
    }
    q.release("p1");
    a.finish(Some(0), 60);
    b.finish(Some(0), 60);
    paired(&q.events(), false);
    let out = b.stdout();
    assert_eq!(green_waits(&out), [q.wl("session", 1)]);
    assert!(
        wait_lines(
            out.split(concat!(me!(), ": green started: claude"))
                .next()
                .unwrap()
        )
        .is_empty()
    );
    assert!(
        wait_lines(
            a.stdout()
                .split(concat!(me!(), ": green ended: exit 0"))
                .next()
                .unwrap()
        )
        .is_empty()
    );
    q.slots_empty();
}
#[test] // AC 18
fn session_and_pr_share_the_session_limit() {
    let q = QueueCase::new("queue-session-pr", 1, 1);
    q.hold("pr-p1");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &[&flag], "p1");
    a.event("pr-start p1");
    let mut b = Run::start(&q, &q.p2, &[&flag], "p2");
    b.line(&q.wl("session", 1));
    assert!(!q.events().contains("start p2"));
    q.release("pr-p1");
    a.finish(Some(0), 60);
    b.finish(Some(0), 60);
    let events = q.events();
    paired(&events, false);
    assert!(events.find("start p2").unwrap() > events.find("pr-end p1").unwrap());
    assert_eq!(green_waits(&b.stdout()), [q.wl("session", 1)]);
}
#[test] // AC 19
fn runner_wait_releases_session_and_two_pr_calls_never_overlap() {
    let q = QueueCase::new("queue-runners", 2, 1);
    q.hold("pr-p1");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &[&flag], "p1");
    a.event("pr-start p1");
    let mut b = Run::start(&q, &q.p2, &[&flag], "p2");
    b.line(&q.wl("runner", 1));
    let p = q.folder.join("session-2.lock");
    assert_eq!(fs::read(&p).unwrap(), b"");
    let probe = OpenOptions::new().read(true).write(true).open(p).unwrap();
    probe.try_lock().expect("waiting PR holds session slot");
    drop(probe);
    q.release("pr-p1");
    a.finish(Some(0), 60);
    b.finish(Some(0), 60);
    let events = q.events();
    paired(&events, true);
    assert!(events.find("pr-start p2").unwrap() > events.find("pr-end p1").unwrap());
    assert_eq!(
        window(
            &b.stdout(),
            concat!(me!(), ": shipcraft pr started: "),
            concat!(me!(), ": shipcraft pr ended: exit 0")
        ),
        [q.wl("runner", 1)]
    );
    assert!(wait_lines(&a.stdout()).is_empty());
}
#[test] // AC 20
fn sigkill_of_orq_keeps_slot_until_orphan_session_group_ends() {
    let q = QueueCase::new("queue-kill", 1, 1);
    q.hold("p1");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &[&flag], "p1");
    a.event("start p1");
    a.once("session record", || {
        !read(&q.p1.join(".git/orq/session.json")).is_empty()
    });
    a.signal("KILL");
    a.finish(None, 10);
    let mut b = Run::start(&q, &q.p2, &[&flag], "p2");
    b.line(&q.wl("session", 1));
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until {
        b.running("orphan holds slot");
        assert!(!q.events().contains("start p2"));
        thread::sleep(POLL);
    }
    q.release("p1");
    let end = Instant::now() + Duration::from_secs(30);
    while !q.events().contains("end p1") {
        b.running("orphan end");
        assert!(Instant::now() < end, "end p1 deadline");
        thread::sleep(POLL);
    }
    b.within(
        "start p2 after orphan ends",
        Duration::from_secs(10),
        || q.events().lines().any(|line| line == "start p2"),
    );
    b.finish(Some(0), 60);
    assert_eq!(green_waits(&b.stdout()), [q.wl("session", 1)]);
}
#[test] // AC 21
fn interrupt_during_wait_preserves_foreign_holder_and_records_interrupted() {
    let q = QueueCase::new("queue-int-wait", 1, 1);
    let (_held, bytes) = q.held_slot();
    let flag = q.flag();
    let mut b = Run::start(&q, &q.p1, &[&flag], "p1");
    let wl = q.wl("session", 1);
    b.line(&wl);
    b.signal("INT");
    b.finish(Some(130), 2);
    assert_eq!(
        b.stdout(),
        format!(
            "{me}: item 901: Fix a word in the README (0.1 Pilot)\n{me}: branch {BRANCH} created from main\n{me}: mechanical lane: no RED and no lock; the green session makes the change\n{me}: green started: claude\n{wl}\n",
            me = me!()
        )
    );
    assert_eq!(
        read(&b.err),
        format!(
            "{me} refused: {me} run was interrupted\nWhy: {me} got SIGINT while no agent session ran\nNext: set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH} to start over (this drops any commit on {BRANCH}), or finish the item by hand on {BRANCH}\n",
            me = me!()
        )
    );
    assert!(!q.c.root.join("events").exists());
    assert_eq!(q.slot_files(), [q.folder.join("session-1.lock")]);
    assert_eq!(fs::read(q.folder.join("session-1.lock")).unwrap(), bytes);
    let journal = read(&q.p1.join(".git/orq/journal.jsonl"));
    let row: Value = serde_json::from_str(journal.lines().last().unwrap()).unwrap();
    assert_eq!(row["result"], "interrupted");
    assert_eq!(row["phase"], "green");
    assert_eq!(row["attempt"], 1);
    assert!(row["session"].is_null());
}
#[test] // AC 22
fn worktree_slot_records_worktree_git_dir_and_releases_after_run() {
    let q = QueueCase::new("queue-worktree", 1, 1);
    q.hold("item-901");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &["--worktree", &flag], "item-901");
    a.event("start item-901");
    let worktree = q.c.root.join("p1.orq/item-901");
    let dir = q.c.git_ok(
        &worktree,
        &["rev-parse", "--path-format=absolute", "--git-dir"],
    );
    holder(
        &q.folder.join("session-1.lock"),
        a.child.id(),
        Path::new(&dir),
    );
    q.release("item-901");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = a.child.try_wait().unwrap() {
            a.reaped = true;
            assert_eq!(status.code(), Some(0), "{}", a.diagnostic());
            break;
        }
        assert!(
            Instant::now() < deadline,
            "exit deadline: {}",
            a.diagnostic()
        );
        thread::sleep(POLL);
    }
    assert!(read(&a.err).is_empty(), "{}", a.diagnostic());
    assert_eq!(
        a.stdout().lines().last(),
        Some(
            format!(
                "{me}: worktree {} removed; {BRANCH} stays",
                worktree.display(),
                me = me!()
            )
            .as_str()
        )
    );
    assert!(wait_lines(&a.stdout()).is_empty());
    q.slots_empty();
}
#[test] // AC 23 control
fn no_queue_ignores_even_a_busy_queue_and_keeps_its_bytes_and_lock() {
    let q = QueueCase::new("queue-none", 1, 1);
    let (_held, bytes) = q.held_slot();
    let mut a = Run::start(&q, &q.p1, &[], "p1");
    a.finish(Some(0), 60);
    let out = a.stdout();
    assert!(wait_lines(&out).is_empty());
    assert!(!out.contains(concat!(me!(), ": slot notice: ")));
    assert_eq!(q.slot_files(), [q.folder.join("session-1.lock")]);
    assert_eq!(fs::read(q.folder.join("session-1.lock")).unwrap(), bytes);
    let probe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(q.folder.join("session-1.lock"))
        .unwrap();
    assert!(probe.try_lock().is_err(), "foreign lock was released");
}
#[test] // AC 24
fn control_character_project_and_regular_file_slot_folder_are_refused() {
    let q = QueueCase::new("queue-paths", 1, 1);
    let p3 = q.c.root.join("p\u{1}3");
    q.project(&p3);
    q.queue(1, 1, &[("p3", &p3)]);
    // JSON and TOML both encode this byte as a Unicode escape; no raw control byte.
    assert!(read(&q.q).contains("\\u0001"));
    let shown = p3.to_str().unwrap().escape_debug().to_string();
    exact(
        &q.output(&p3, "901", &[&q.flag()]),
        1,
        "",
        &format!(
            "{me} refused: project {shown} cannot take slots\nWhy: its path {shown} holds a control character, which a slot file cannot record\nNext: move the project to a path without control characters, or run {me} run without --queue\n",
            me = me!()
        ),
    );
    assert!(!q.folder.exists());
    assert!(!p3.join(".git/orq").exists());
    q.queue(1, 1, &[("p1", &q.p1)]);
    fs::write(&q.folder, "").unwrap();
    let f = q.folder.display();
    exact(
        &q.output(&q.p1, "901", &[&q.flag()]),
        1,
        "",
        &format!(
            "{me} refused: queue folder {f} cannot be used\nWhy: {f} is not a folder\nNext: make {f} a folder {me} can write, or run {me} run without --queue\n",
            me = me!()
        ),
    );
    assert!(q.folder.is_file());
    assert!(fs::read(&q.folder).unwrap().is_empty());
    q.no_run(&q.p1);
}
#[test] // AC 25
fn interrupted_session_group_ends_and_next_run_needs_no_slot_wait() {
    let q = QueueCase::new("queue-int-session", 1, 1);
    q.hold("p1");
    let flag = q.flag();
    let mut a = Run::start(&q, &q.p1, &[&flag], "p1");
    a.event("start p1");
    a.once("session record", || {
        !read(&q.p1.join(".git/orq/session.json")).is_empty()
    });
    let pid = read(&q.c.root.join("pid-p1"))
        .trim()
        .parse::<u32>()
        .unwrap();
    a.signal("INT");
    a.finish(Some(130), 10);
    let deadline = Instant::now() + Duration::from_secs(10);
    while kill("0", &format!("-{pid}")) {
        assert!(
            Instant::now() < deadline,
            "interrupted session group still lives"
        );
        thread::sleep(POLL);
    }
    q.release("p1");
    let mut b = Run::start(&q, &q.p2, &[&flag], "p2");
    b.finish(Some(0), 60);
    assert!(q.events().contains("start p2"));
    assert!(wait_lines(&b.stdout()).is_empty());
}
