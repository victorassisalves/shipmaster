#![allow(dead_code)]
//! Item 052: real CLI, git and locks, with no live hosting or agents.
include!("fixtures/me.rs");

#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use std::collections::BTreeSet;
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
                &format!("# Item {id}: w\n\nArea: {area}\n\n## Discovery card\n- Problem: the queue needs a card.\n{}\n## Acceptance criteria (countable)\n1. A first criterion.\n2. A second criterion.\n",if *id=="902"{"- Success signal: the complete item starts.\n"}else{""}),
            );
        }
        self.c.git_ok(&self.p, &["add", "--all"]);
        self.c.git_ok(&self.p, &["commit", "-m", "baseline"]);
    }
    fn queue(&self, ids: &[&str]) {
        fs::write(
            &self.q,
            format!(
                "[projects.p1]\npath = {}\ncard_gate = true\n[queue]\nnow = {}\n",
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
        let mut cmd = self.command(&["queue", self.q.to_str().unwrap()]);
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

fn fixture(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.project(&[("901", "a"), ("902", "b")]);
    f.queue(&["901", "902"]);
    f
}
fn gate_off(f: &Fixture) {
    let s = fs::read_to_string(&f.q).unwrap();
    fs::write(&f.q, s.replace("card_gate = true\n", "")).unwrap();
}
fn no_item_journal(f: &Fixture, id: &str) {
    let folder = f.c.root.join(format!("p1.orq/item-{id}"));
    assert!(!folder.exists(), "{}", folder.display());
    // A refused start has no checkout journal, nor a journal in any worktree git dir.
    fn scan(path: &Path, id: &str) {
        if !path.exists() {
            return;
        }
        for e in fs::read_dir(path).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                scan(&p, id);
            } else if p.file_name().is_some_and(|n| n == "journal.jsonl") {
                let text = fs::read_to_string(&p).unwrap();
                for line in text.lines() {
                    let row: serde_json::Value = serde_json::from_str(line).unwrap();
                    assert_ne!(row["item"], id, "{line}");
                }
            }
        }
    }
    scan(&f.p.join(".git"), id);
}
// Schema table is data: extra keys are permitted, every specified key is required.
fn table(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "document" => &[
            ("schema", "str"),
            ("version", "int"),
            ("file", "str"),
            ("limits", "limits"),
            ("projects", "[project]"),
            ("slots", "slots"),
            ("entries", "[entry]"),
        ],
        "limits" => &[
            ("wip", "wip_count"),
            ("sessions", "count"),
            ("runners", "count"),
        ],
        "count" => &[("used", "int"), ("allowed", "int")],
        "wip_count" => &[("used", "int?"), ("allowed", "int")],
        "project" => &[
            ("name", "str"),
            ("path", "str"),
            ("problem", "str?"),
            ("stale_base", "str"),
            ("wip", "wip_count"),
            ("in_progress", "[str]"),
            ("items", "[item]"),
        ],
        "item" => &[
            ("id", "str"),
            ("areas", "str"),
            ("held_areas", "str?"),
            ("item_file_error", "str?"),
            ("worktree", "str?"),
            ("old_layout", "bool"),
            ("branches", "[str]"),
            ("item_lock", "item_lock?"),
            ("item_lock_error", "str?"),
            ("run_lock", "run_lock?"),
            ("run_lock_error", "str?"),
            ("last_row", "row?"),
        ],
        "item_lock" => &[
            ("path", "str"),
            ("held", "bool"),
            ("pid", "int?"),
            ("since", "str?"),
            ("areas", "str?"),
        ],
        "run_lock" => &[
            ("path", "str"),
            ("pid", "int?"),
            ("item", "str?"),
            ("since", "str?"),
        ],
        "row" => &[
            ("kind", "str"),
            ("phase", "str"),
            ("attempt", "int"),
            ("at", "str"),
            ("result", "str?"),
        ],
        "slots" => &[("sessions", "[slot]"), ("runners", "[slot]")],
        "slot" => &[
            ("index", "int"),
            ("state", "str"),
            ("pid", "int?"),
            ("alive", "str?"),
            ("session_dir", "str?"),
            ("detail", "str?"),
            ("path", "str?"),
        ],
        "entry" => &[
            ("list", "str"),
            ("project", "str"),
            ("item", "str"),
            ("state", "str"),
            ("start", "str?"),
            ("reason", "str?"),
            ("phase", "str?"),
            ("holder", "str?"),
            ("area", "str?"),
            ("text", "str"),
        ],
        _ => panic!("unknown schema table {kind}"),
    }
}
fn typed(v: &Value, ty: &str, visited: &mut BTreeSet<String>) {
    if let Some(inner) = ty.strip_suffix('?') {
        if !v.is_null() {
            typed(v, inner, visited);
        }
        return;
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        for el in v
            .as_array()
            .unwrap_or_else(|| panic!("expected {ty}, got {v}"))
        {
            typed(el, inner, visited);
        }
        return;
    }
    match ty {
        "str" => assert!(v.is_string(), "expected {ty}: {v}"),
        "int" => assert!(v.is_i64() || v.is_u64(), "expected {ty}: {v}"),
        "bool" => assert!(v.is_boolean(), "expected {ty}: {v}"),
        _ => {
            visited.insert(if ty == "wip_count" { "count" } else { ty }.into());
            let obj = v
                .as_object()
                .unwrap_or_else(|| panic!("expected {ty} object: {v}"));
            for (key, sub) in table(ty) {
                typed(
                    obj.get(*key)
                        .unwrap_or_else(|| panic!("missing {ty}.{key}")),
                    sub,
                    visited,
                );
            }
        }
    }
}
fn check(v: &Value) -> BTreeSet<String> {
    let mut visited = BTreeSet::new();
    typed(v, "document", &mut visited);
    assert_eq!(v["schema"], concat!(json_name!(), "-status"));
    assert_eq!(v["version"], 1);
    visited
}
fn item_json<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["projects"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .unwrap()
}

#[test] // 17
fn status_text_and_version_one_json_show_gate_and_card_even_when_off() {
    let f = fixture("052-status");
    let expected = json!({"complete":false,"criteria":2,"gaps":["signal"],"text":"no Success signal bullet with text under ## Discovery card"});
    for gated in [true, false] {
        if !gated {
            gate_off(&f);
        }
        let out = f
            .command(&["status", f.q.to_str().unwrap()])
            .output()
            .unwrap();
        ok(&out);
        let output = text(&out.stdout);
        let ls: Vec<_> = output.lines().filter(|l| l.starts_with("now ")).collect();
        assert_eq!(
            ls,
            [
                if gated {
                    "now p1 901: waits: discovery card: no Success signal bullet with text under ## Discovery card; areas a"
                } else {
                    "now p1 901: can start (fresh); areas a"
                },
                "now p1 902: can start (fresh); areas b"
            ]
        );
        let out = f
            .command(&["status", f.q.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        ok(&out);
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        check(&v);
        assert_eq!(v["projects"][0]["card_gate"], gated);
        assert_eq!(item_json(&v, "901")["card"], expected);
        let entry = v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["item"] == "901")
            .unwrap();
        assert_eq!(entry["state"], if gated { "waits" } else { "can_start" });
        if gated {
            assert_eq!(entry["reason"], "card");
        }
    }
}
