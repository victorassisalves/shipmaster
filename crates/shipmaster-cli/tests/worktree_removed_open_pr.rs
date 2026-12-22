//! Item 158 (E40): removing a worktree does not finish an open PR.
#![allow(dead_code)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
mod support;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};
use support::{Case, quote};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const B: &str = "item/901-w";
const U: &str = "https://example.invalid/pull/13";
const T0: &str = "2026-01-05T10:00:00.000Z";
const T1: &str = "2026-01-05T10:05:00.000Z";
fn row(start: bool, result: &str) -> Value {
    if start {
        json!({"v":1,"kind":"start","item":"901","phase":"green","attempt":1,"agent":"claude","model":null,"effort":null,"at":T0,"pack":"none","red_commit":null,"lock":null})
    } else {
        json!({"v":1,"kind":"end","item":"901","phase":"green","attempt":1,"at":T1,"result":result,"exit":0,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null})
    }
}
struct Fixture {
    c: Case,
    q: PathBuf,
    folder: PathBuf,
    wt: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let c = Case::new(name);
        c.init();
        for dir in ["queues", "tmp"] {
            fs::create_dir(c.root.join(dir)).unwrap();
        }
        c.write("README.md", "baseline\n");
        c.write(
            "docs/items/item-901-w.md",
            "# Item 901: w\n\nLane: mechanical\nArea: a\n",
        );
        c.write(
            ".shipcraft.toml",
            "test_globs = [\"tests/**\"]\n\n[roles]\ngreen = { agent = \"codex\" }\n",
        );
        c.git(&["add", "--all"]);
        c.git(&["commit", "-m", "baseline"]);
        let q = c.root.join("queues/q.toml");
        fs::write(
            &q,
            format!(
                "[projects.p1]\npath = {}\n[queue]\nnow = [\"p1 901\"]\n",
                json!(c.project)
            ),
        )
        .unwrap();
        let folder = c.root.join("queues/q.toml.orq");
        let wt = PathBuf::from(format!("{}.orq/item-901", c.project.display()));
        let f = Self { c, q, folder, wt };
        f.tools();
        f
    }
    fn fake(&self, name: &str, body: &str) {
        let p = self.c.root.join("bin").join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn tools(&self) {
        let p = |name: &str| quote(&self.c.root.join(name));
        self.fake(
            "shipcraft",
            &format!(
                r#"case "$1" in
status) printf 'shipcraft: branch item/901-w\nshipcraft: open locks: none\n';;
report) printf '{{"schema":"shipcraft-report","version":1,"locks":[],"prs":[],"fixes":[]}}\n';;
pr)
 [ "$#" = 5 ] && [ "$2" = --title ] && [ "$4" = --body ] || exit 97
 if [ -f {hold_push} ]; then
  /usr/bin/touch {push_held}
  /usr/bin/touch {entered}
  while [ -f {hold_push} ]; do /bin/sleep 0.02; done
 fi
 git rev-parse HEAD > {head}.tmp || exit 97
 /bin/mv {head}.tmp {head}
 printf '13\n' >> {pushes}
 /usr/bin/touch {done}
 ;;
*) exit 97;; esac"#,
                hold_push = p("hold-push"),
                push_held = p("push-held"),
                entered = p("held"),
                head = p("remote-head"),
                pushes = p("pushes"),
                done = p("fake-done")
            ),
        );
        self.fake("gh",&format!(r#"case "$1:$2" in
pr:view)
 h=$(/bin/cat {head}) || exit 97
 local=$(git rev-parse HEAD) || exit 97
 if [ "$3" = 13 ] && [ "$h" != "$local" ] && [ -f {hold_read} ]; then
  /usr/bin/touch {entered}
  while [ -f {hold_read} ]; do /bin/sleep 0.02; done
 fi
 if [ "$3" = 13 ] && [ "$h" != "$local" ] && [ -f {fail_read} ]; then
  printf 'HTTP 502\n' >&2; exit 1
 fi
 if [ "$3" = 13 ] && [ "$h" = "$local" ] && [ -f {resume} ]; then /usr/bin/touch {merged}; fi
 state=OPEN; merge=null
 if [ -f {merged} ]; then state=MERGED; merge='{{"oid":"042d9f72856b2055767864d16ee947dea750d7c3"}}'; fi
 printf '{{"number":13,"state":"%s","headRefOid":"%s","mergeCommit":%s,"url":"{U}"}}\n' "$state" "$h" "$merge"
 ;;
api:*) h=$(git rev-parse HEAD) || exit 97
 printf '{{"sha":"%s","statuses":[{{"context":"shipcraft/ci","state":"success","description":"on this machine: CI passed"}},{{"context":"shipcraft/review","state":"success","description":"on this machine: APPROVE, Blocking 0 (codex)"}}]}}\n' "$h";;
*) exit 97;; esac"#,head=p("remote-head"),hold_read=p("hold-read"),entered=p("held"),fail_read=p("fail-read"),resume=p("resume"),merged=p("merged")));
        self.fake(
            "codex",
            &format!(
                r#"out=
while [ "$#" -gt 0 ]; do
 if [ "$1" = -o ] && [ "$#" -gt 1 ]; then out=$2; shift; fi
 shift
done
[ -n "$out" ] || exit 97
/bin/cat > {input}
printf 'session\n' >> {sessions}
printf 'CHANGE\n' >> README.md
git add -- README.md && git commit -q -m 'fix: requested change' || exit 97
printf 'Done.\n' > "$out"
/bin/cat {events}
"#,
                input = p("agent-input"),
                sessions = p("sessions"),
                events = quote(&support::fixture("codex-red-events.jsonl"))
            ),
        );
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = self
            .c
            .clean_command(Path::new(BIN), self.q.parent().unwrap());
        cmd.env("PATH", self.c.child_path())
            .env("TMPDIR", self.c.root.join("tmp"))
            .args(args);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GH_")
                || name.to_string_lossy().starts_with("GITHUB_")
                || name.to_string_lossy().starts_with("SHIPCRAFT_")
            {
                cmd.env_remove(name);
            }
        }
        cmd
    }
    fn query(&self, sub: &str) -> Value {
        let out = self
            .cmd(&[sub, self.q.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        success(&out);
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn entries(&self) -> Vec<Value> {
        self.query("pending")["entries"].as_array().unwrap().clone()
    }
    fn log(&self) -> String {
        fs::read_to_string(self.folder.join("logs/p1-901.log")).unwrap_or_default()
    }
    fn answer(&self, id: &str, note: Option<&str>, json: bool) -> Output {
        let mut cmd = self.cmd(&["answer", self.q.to_str().unwrap(), id, "change"]);
        if json {
            cmd.arg("--json");
        }
        if let Some(note) = note {
            let mut child = cmd
                .arg("--note")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(note.as_bytes())
                .unwrap();
            bounded(&mut child)
        } else {
            cmd.output().unwrap()
        }
    }
    fn message(&self) -> Value {
        let status = self.query("status");
        status["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["item"] == "901")
            .unwrap()["message"]
            .clone()
    }
    fn seed(&self, result: &str, merge: bool) -> Option<File> {
        self.c
            .git(&["worktree", "add", self.wt.to_str().unwrap(), "-b", B]);
        self.c.write_at(&self.wt, "README.md", "green\n");
        self.c.git_ok(&self.wt, &["add", "--all"]);
        self.c.git_ok(&self.wt, &["commit", "-m", "green"]);
        self.c.write(
            ".git/orq/journal.jsonl",
            &format!("{}\n{}\n", row(true, result), row(false, result)),
        );
        if !merge {
            return None;
        }
        let head = self.c.git_ok(&self.wt, &["rev-parse", "HEAD"]);
        fs::create_dir_all(self.folder.join("logs")).unwrap();
        fs::write(self.folder.join("logs/p1-901.log"), format!("shipmaster: pr #13 {U} at {head}\nshipmaster: waiting for your merge of PR #13 (shipcraft merge 13, or the button on {U}); shipmaster never merges\n")).unwrap();
        let p = self.folder.join("items/p1-901.lock");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, format!("{}\n", json!({"v":1,"pid":std::process::id(),"project":"p1","id":"901","areas":"a","since":T1,"step":"merge_wait"}))).unwrap();
        let file = OpenOptions::new().read(true).write(true).open(p).unwrap();
        file.try_lock().unwrap();
        Some(file)
    }
}
fn success(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn eventually(f: &Fixture, description: &str, mut condition: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(60);
    while !condition() {
        assert!(
            !f.log().contains("shipmaster queue: pid "),
            "{description}; run ended:\n{}",
            f.log()
        );
        assert!(Instant::now() < until, "{description}; log:\n{}", f.log());
        std::thread::sleep(Duration::from_millis(25));
    }
}
fn bounded(child: &mut Child) -> Output {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output_owned();
        }
        assert!(Instant::now() < until, "command did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}
// wait_with_output consumes Child; use replace-free pipe draining after try_wait instead.
trait Collected {
    fn wait_with_output_owned(&mut self) -> Output;
}
impl Collected for Child {
    fn wait_with_output_owned(&mut self) -> Output {
        use std::io::Read;
        let status = self.wait().unwrap();
        let mut stdout = vec![];
        let mut stderr = vec![];
        if let Some(mut p) = self.stdout.take() {
            p.read_to_end(&mut stdout).unwrap();
        }
        if let Some(mut p) = self.stderr.take() {
            p.read_to_end(&mut stderr).unwrap();
        }
        Output {
            status,
            stdout,
            stderr,
        }
    }
}
struct Running<'a> {
    f: &'a Fixture,
    child: Child,
}
impl<'a> Running<'a> {
    fn start(f: &'a Fixture) -> Self {
        let child = f
            .cmd(&["queue", f.q.to_str().unwrap(), "--once"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Self { f, child }
    }
    fn end(&mut self) -> Output {
        bounded(&mut self.child)
    }
}
impl Drop for Running<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.f.c.root.join("hold-read"));
        let _ = fs::remove_file(self.f.c.root.join("hold-push"));
        if self.child.try_wait().ok().flatten().is_none() {
            if let Ok(s) = fs::read_to_string(self.f.folder.join("items/p1-901.lock"))
                && let Ok(v) = serde_json::from_str::<Value>(&s)
                && let Some(pid) = v["pid"].as_u64()
            {
                let _ = Command::new("/bin/kill")
                    .args(["-KILL", &pid.to_string()])
                    .status();
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        // Held children may outlive the run. Wait for their final write before Case::drop.
        if self.f.c.root.join("push-held").exists() {
            let until = Instant::now() + Duration::from_secs(5);
            while !self.f.c.root.join("fake-done").exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
fn next(change: &str, number: bool) -> String {
    let (on, merge) = if number {
        ("PR #13", "PR #13")
    } else {
        ("the item's PR", "that PR")
    };
    format!(
        "the PR stage stopped after the change {change}, and no queue log shows that change on {on}; do not merge {merge} yet: its checks can pass without the change; when the refusal below names the change, do what its Next says; else run the command: it reads the PR, pushes the change if it is not there and waits for your merge, or it refuses and says what to do (it can start a paid fix or review)"
    )
}
fn interruption(signal: &str, change: &str) -> String {
    format!(
        "shipmaster refused: shipmaster run was interrupted\nWhy: shipmaster got {signal} after the change {change} was committed and before shipmaster read it on PR #13, so that PR may not hold the change\nNext: do not merge PR #13 yet: its checks can pass without the change ({U}); run shipmaster run again: it reads PR #13 again, and pushes the change {change} only when that PR can still take it; do not run shipcraft pr on {B} before that: it can open a second PR"
    )
}
fn retry(f: &Fixture, id: &str, note: bool) {
    let mut cmd = f.cmd(&["answer", f.q.to_str().unwrap(), id, "retry"]);
    if note {
        let mut child = cmd
            .arg("--note")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"Please make the change.")
            .unwrap();
        success(&bounded(&mut child));
    } else {
        success(&cmd.output().unwrap());
    }
}
fn state(f: &Fixture) -> Value {
    f.query("status")["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["item"] == "901")
        .unwrap()
        .clone()
}
fn assert_waiting(f: &Fixture) {
    let entry = state(f);
    assert_eq!(entry["state"], "waits_for_person", "{entry}");
    assert_eq!(entry["reason"], "ok_end", "{entry}");
}
fn assert_pending(f: &Fixture, id: &str, next: &str) {
    let entries = f.entries();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry["id"], id);
    assert_eq!(entry["action"], "pr_stage");
    assert_eq!(entry["pr"]["number"], 13);
    assert_eq!(entry["next"], next);
    assert_eq!(entry["accepts"], json!([]));
    assert_eq!(
        entry["command"]["argv"],
        json!([
            BIN,
            "run",
            f.c.project,
            "901",
            "--worktree",
            format!("--queue={}", f.q.display())
        ])
    );
}
fn removed_green(name: &str) -> Fixture {
    let f = Fixture::new(name);
    drop(f.seed("ok", true));
    fs::remove_file(f.folder.join("items/p1-901.lock")).unwrap();
    let head = f.c.git_ok(&f.wt, &["rev-parse", "HEAD"]);
    fs::write(f.c.root.join("remote-head"), format!("{head}\n")).unwrap();
    f.c.git(&["worktree", "remove", f.wt.to_str().unwrap()]);
    f
}
#[test]
fn a_stopped_change_whose_worktree_was_removed_is_not_done_and_is_pending() {
    let f = Fixture::new("158-change");
    f.seed("ok", false);
    let head = f.c.git_ok(&f.wt, &["rev-parse", "HEAD"]);
    fs::write(f.c.root.join("remote-head"), format!("{head}\n")).unwrap();
    let id = f.entries()[0]["id"].as_str().unwrap().to_owned();
    retry(&f, &id, true);
    fs::write(f.c.root.join("hold-read"), "hold").unwrap();
    let mut run = Running::start(&f);
    eventually(&f, "PR read held before push", || {
        f.c.root.join("held").exists()
    });
    let lock: Value =
        serde_json::from_str(&fs::read_to_string(f.folder.join("items/p1-901.lock")).unwrap())
            .unwrap();
    let out = Command::new("/bin/kill")
        .args(["-INT", &lock["pid"].as_u64().unwrap().to_string()])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    eventually(&f, "interrupt refusal", || {
        f.log()
            .contains("shipmaster refused: shipmaster run was interrupted")
    });
    fs::remove_file(f.c.root.join("hold-read")).unwrap();
    run.end();
    drop(run);
    let change = f.c.git_ok(&f.wt, &["rev-parse", "HEAD"]);
    assert_ne!(change, head);
    assert_eq!(
        fs::read_to_string(f.c.root.join("remote-head"))
            .unwrap()
            .trim(),
        head
    );
    assert!(!f.c.root.join("pushes").exists());
    f.c.git(&["worktree", "remove", f.wt.to_str().unwrap()]);
    assert_eq!(f.c.git(&["rev-parse", B]), change);
    assert_waiting(&f);
    assert_pending(&f, "p1/901/ok_end/fix-1", &next(&change, true));

    fs::write(f.c.root.join("resume"), "yes").unwrap();
    let out = f
        .cmd(&[
            "run",
            f.c.project.to_str().unwrap(),
            "901",
            "--worktree",
            &format!("--queue={}", f.q.display()),
        ])
        .output()
        .unwrap();
    success(&out);
    assert_eq!(
        fs::read_to_string(f.c.root.join("remote-head"))
            .unwrap()
            .trim(),
        change
    );
    assert_eq!(state(&f)["state"], "done");
    assert!(f.entries().is_empty());
    assert!(!f.wt.exists());
}
#[test]
fn a_green_item_whose_worktree_was_removed_before_the_merge_is_not_done() {
    let f = removed_green("158-green");
    assert_waiting(&f);
    assert_eq!(state(&f)["text"], "waits for a person: green ended ok");
    assert_pending(
        &f,
        "p1/901/ok_end/green-1",
        "the PR stage stopped; merge PR #13 yourself once its checks pass (shipcraft merge 13; shipmaster never merges), then run the command, which sees the merge, ends the item and removes its worktree; run it before the merge and it waits for the merge again, starts a paid fix or review, or refuses again",
    );
}
#[test]
fn a_retry_never_starts_an_item_whose_worktree_was_removed() {
    let f = removed_green("158-retry");
    // Its output is outside this item's contract; only the queue's behavior matters.
    f.cmd(&[
        "answer",
        f.q.to_str().unwrap(),
        "p1/901/ok_end/green-1",
        "retry",
    ])
    .output()
    .unwrap();
    let out = f
        .cmd(&["queue", f.q.to_str().unwrap(), "--once"])
        .output()
        .unwrap();
    success(&out);
    assert!(!f.log().contains("queue: starting"), "{}", f.log());
    assert!(!f.wt.exists());
    assert!(!f.c.root.join("sessions").exists());
    assert_waiting(&f);
}
