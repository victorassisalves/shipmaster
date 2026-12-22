//! Item 065: status, pending, and queue use a recorded merge without a branch.
include!("fixtures/me.rs");

#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Output, Stdio},
    thread,
    time::{Duration, Instant},
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const H: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const M: &str = "cccccccccccccccccccccccccccccccccccccccc";
const SB: &str = concat!("stale base: not checked; ", me!(), " status never fetches");
struct Fixture {
    c: Case,
    p1: PathBuf,
    q: PathBuf,
}
impl Fixture {
    fn new(name: &str, ids: &[&str]) -> Self {
        let c = Case::new(&format!("065-{name}"));
        let p1 = c.root.join("p1");
        c.init_at(&p1);
        c.write_at(
            &p1,
            ".shipcraft.toml",
            include_str!("fixtures/shipcraft.toml"),
        );
        for id in ids {
            c.write_at(
                &p1,
                &format!("docs/items/item-{id}-w.md"),
                &format!("# Item {id}: w\n\nArea: a{id}\n"),
            );
        }
        c.git_ok(&p1, &["add", "--all"]);
        c.git_ok(&p1, &["commit", "-m", "items"]);
        for dir in ["queues", "tmp"] {
            fs::create_dir(c.root.join(dir)).unwrap();
        }
        for name in ["git", "shipcraft", "gh", "codex", "claude"] {
            let body = if name == "git" {
                format!("exec {} \"$@\"", quote(&c.git_program))
            } else {
                format!(
                    "printf '%s\\n' '{name}' >> {}\nexit 97",
                    quote(&c.root.join("ran"))
                )
            };
            let path = c.root.join("bin").join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let q = c.root.join("queues/q.toml");
        let now: Vec<_> = ids.iter().map(|id| format!("p1 {id}")).collect();
        fs::write(
            &q,
            format!(
                "[limits]\nwip = 4\n[projects.p1]\npath = {}\n[queue]\nnow = {}\n",
                json!(p1),
                json!(now)
            ),
        )
        .unwrap();
        Self { c, p1, q }
    }
    fn journal(&self, rows: &[Value]) {
        fs::create_dir_all(self.p1.join(".git/orq")).unwrap();
        fs::write(
            self.p1.join(".git/orq/journal.jsonl"),
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    }
    fn orq(&self, command: &str, flags: &[&str]) -> Output {
        let mut child = self
            .c
            .clean_command(Path::new(BIN), self.q.parent().unwrap())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.c.root.join("bin").display()),
            )
            .env("TMPDIR", self.c.root.join("tmp"))
            .env_remove("ORQ_SESSION")
            .env_remove("SHIPMASTER_SESSION")
            .arg(command)
            .arg(&self.q)
            .args(flags)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if started.elapsed() > Duration::from_secs(30) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!(
                    "timeout {me} {command} {} {flags:?}",
                    self.q.display(),
                    me = me!()
                );
            }
            thread::sleep(Duration::from_millis(50));
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(!self.c.root.join("ran").exists(), "an external tool ran");
        out
    }
    fn lines(&self, command: &str, flags: &[&str]) -> Vec<String> {
        let out = self.orq(command, flags);
        text(&out.stdout)
            .strip_suffix('\n')
            .expect("final newline")
            .split('\n')
            .map(str::to_owned)
            .collect()
    }
    fn json(&self, command: &str) -> Value {
        serde_json::from_slice(&self.orq(command, &["--json"]).stdout).unwrap()
    }
    fn none(&self) -> Vec<String> {
        vec![
            format!("{me} pending of {}", self.q.display(), me = me!()),
            format!(
                "pending: 0 waiting for a person; {me} status {} shows the rest",
                self.q.display(),
                me = me!()
            ),
        ]
    }

    fn status_is(&self, wip: u32, entries: &[&str]) {
        let mut want = vec![
            format!("{me} status of {}", self.q.display(), me = me!()),
            format!("limits: work in progress {wip} of 4, sessions 0 of 2, runners 0 of 1"),
            format!(
                "project p1 {}: work in progress {wip} of 2{}",
                self.p1.display(),
                if wip == 1 { ": 907 (*)" } else { "" }
            ),
        ];
        want.extend(entries.iter().map(|s| (*s).into()));
        want.push(SB.into());
        assert_eq!(self.lines("status", &[]), want);
    }
}
fn start_row(item: &str, phase: &str, at: &Value) -> Value {
    let red = phase == "red";
    json!({"v":1,"kind":"start","item":item,"phase":phase,"attempt":1,"agent":if red{"codex"}else{"claude"},"model":if red{Some("gpt-6.1-sol")}else{None},"effort":if red{Some("medium")}else{None},"at":at,"pack":"none","red_commit":null,"lock":null})
}
fn end_row(item: &str, phase: &str, at: &Value, interrupted: bool) -> Value {
    let red = phase == "red";
    json!({"v":1,"kind":"end","item":item,"phase":phase,"attempt":1,"at":at,"result":if interrupted{"interrupted"}else{"ok"},"exit":if interrupted{None}else{Some(0)},"timed_out":false,"session":if interrupted{None}else{Some("00000000-0000-0000-0000-000000000000")},"tokens":if interrupted{json!({"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0})}else if red{json!({"input":181037,"cache_read":154368,"cache_write":0,"output":868,"reasoning":143})}else{json!({"input":10,"cache_read":309274,"cache_write":62569,"output":1010,"reasoning":59})},"cost_usd":if interrupted||red{None}else{Some(0.5826468)},"red_commit":null,"lock":null})
}

fn attempt(id: &str, phase: &str, n: u32) -> Vec<Value> {
    let at = json!("2026-12-10T10:00:00.000Z");
    let mut rows = vec![start_row(id, phase, &at), end_row(id, phase, &at, false)];
    for r in &mut rows {
        r["attempt"] = json!(n);
    }
    rows
}
fn merged(id: &str) -> Value {
    json!({"v":1,"kind":"merged","item":id,"at":"2026-12-10T11:00:00.000Z","pr":7,"head":H,"merge_commit":M,"branch":format!("item/{id}-w"),"lock":null})
}
#[test]
fn merge_row_last_makes_item_done_without_branch() {
    let f = Fixture::new("done", &["901", "904"]);
    let mut rows = attempt("901", "green", 1);
    rows.extend([merged("901"), merged("904")]);
    f.journal(&rows);
    f.status_is(
        0,
        &[
            "now p1 901: done; areas a901; last green 1 ok",
            "now p1 904: done; areas a904",
        ],
    );
    let v = f.json("status");
    let entries = v["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(entry["state"], "done");
        assert_eq!(entry["reason"], Value::Null);
    }
    assert_eq!(v["projects"][0]["items"][0]["last_row"]["kind"], "end");
    assert_eq!(v["projects"][0]["items"][0]["last_row"]["phase"], "green");
    assert_eq!(v["projects"][0]["items"][0]["last_row"]["result"], "ok");
    assert_eq!(f.lines("pending", &[]), f.none());
    assert_eq!(
        f.lines("queue", &["--once"]),
        [concat!(
            me!(),
            " queue: done (--once): every child this ",
            me!(),
            " queue started has ended"
        )]
    );
}
#[test]
fn row_after_merge_cancels_done_but_draft_row_does_not() {
    let f = Fixture::new("order", &["902", "905"]);
    let mut rows = attempt("902", "green", 1);
    rows.push(merged("902"));
    rows.extend(attempt("902", "green", 2));
    rows.extend(attempt("905", "green", 1));
    rows.push(merged("905"));
    rows.extend(attempt("905", "draft", 1));
    f.journal(&rows);
    f.status_is(
        0,
        &[
            "now p1 902: waits for a person: green ended ok; areas a902; last green 2 ok",
            "now p1 905: done; areas a905; last green 1 ok",
        ],
    );
    let v = f.json("pending");
    let entries = v["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["id"], "p1/902/ok_end/green-2");
}
#[test]
fn merged_item_with_kept_worktree_waits_for_a_person() {
    let f = Fixture::new("kept", &["907"]);
    let mut rows = attempt("907", "green", 1);
    rows.push(merged("907"));
    f.journal(&rows);
    let w = PathBuf::from(format!("{}.orq/item-907", f.p1.display()));
    f.c.git_ok(
        &f.p1,
        &["worktree", "add", "-b", "item/907-w", w.to_str().unwrap()],
    );
    f.status_is(
        1,
        &["now p1 907: waits for a person: green ended ok; areas a907; last green 1 ok"],
    );
}
#[test]
fn ok_end_without_merge_row_keeps_todays_state() {
    let f = Fixture::new("old", &["903", "906"]);
    let mut rows = attempt("903", "green", 1);
    rows.extend(attempt("906", "green", 1));
    f.journal(&rows);
    f.c.git_ok(&f.p1, &["branch", "item/906-w"]);
    f.status_is(
        0,
        &[
            "now p1 903: waits for a person: green ended ok; areas a903; last green 1 ok",
            // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
            "now p1 906: waits for a person: green ended ok; areas a906; last green 1 ok",
        ],
    );
}
