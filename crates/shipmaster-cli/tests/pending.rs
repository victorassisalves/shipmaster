//! Item 053: read-only pending inbox, acceptance criteria 2–14.
include!("fixtures/me.rs");

#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use shipmaster_adapter_item_files::QueueFile;
use shipmaster_core::{QueueSource, pending_shell_quote as q};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const T0: &str = "2026-01-05T10:00:00.000Z";
const T1: &str = "2026-01-05T10:05:00.000Z";
const RERUN: &str = "  next: read the evidence below; once the cause is fixed, run the command, which resumes the item or refuses again";
const OK_END: &str = concat!(
    "  next: the PR stage stopped and no queue log names its PR; merge the item's PR yourself once its checks pass (",
    me!(),
    " never merges), then run the command, which sees the merge, ends the item and removes its worktree; run it before the merge and it waits for the merge again, starts a paid fix or review, or refuses again"
);
const REPAIR: &str = concat!(
    "if it is, repair it by hand as AGENTS.md says (a new RED session runs shipcraft red --redo on the item's branch); if not, finish the GREEN by hand, or fix the item file and start over on a new branch; ",
    me!(),
    " run does not run this repair again, so no command is given"
);
fn start(i: &str, p: &str, n: u32, at: &str) -> Value {
    let mut r = json!({"v":1,"kind":"start","item":i,"phase":p,"attempt":n,"agent":"codex","model":null,"effort":null,"at":at,"pack":"none","red_commit":null,"lock":null});
    if p == "fix" {
        r["reason"] = json!("review");
        r["head"] = json!("68d2538787714139583150e290eeaac5d4742506");
    }
    r
}
fn end(i: &str, p: &str, n: u32, at: &str, result: &str) -> Value {
    json!({"v":1,"kind":"end","item":i,"phase":p,"attempt":n,"at":at,"result":result,"exit":null,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null})
}
fn pair(i: &str, p: &str, result: &str) -> Vec<Value> {
    vec![start(i, p, 1, T0), end(i, p, 1, T1, result)]
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn lines(out: &Output) -> Vec<String> {
    text(&out.stdout)
        .strip_suffix('\n')
        .expect("final newline")
        .split('\n')
        .map(str::to_owned)
        .collect()
}
fn ids(v: &Value) -> Vec<&str> {
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect()
}
fn block(ls: &[String], id: &str) -> Vec<String> {
    let first = ls
        .iter()
        .position(|s| s.starts_with(&format!("{id}: ")))
        .unwrap();
    let count = 1 + ls[first + 1..]
        .iter()
        .take_while(|s| s.starts_with("  "))
        .count();
    ls[first..first + count].to_vec()
}
#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    mode: u32,
    kind: &'static str,
    bytes: Vec<u8>,
    modified: std::time::SystemTime,
}
fn snap(root: &Path) -> Vec<Stamp> {
    fn walk(p: &Path, out: &mut Vec<Stamp>) {
        let m = fs::symlink_metadata(p).unwrap();
        let (kind, bytes) = if m.file_type().is_symlink() {
            (
                "link",
                fs::read_link(p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            )
        } else if m.is_dir() {
            ("dir", vec![])
        } else {
            ("file", fs::read(p).unwrap())
        };
        out.push(Stamp {
            path: p.into(),
            mode: m.permissions().mode(),
            kind,
            bytes,
            modified: m.modified().unwrap(),
        });
        if m.is_dir() {
            for e in fs::read_dir(p).unwrap() {
                walk(&e.unwrap().path(), out);
            }
        }
    }
    let mut out = vec![];
    walk(root, &mut out);
    out.retain(|s| s.path != root.join("git-calls") && s.path != root.join("gh-calls"));
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}
struct Fixture {
    c: Case,
    p1: PathBuf,
    p2: PathBuf,
    q: PathBuf,
    f: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let c = Case::new(name);
        let p1 = c.root.join("p1");
        let p2 = c.root.join("p2");
        c.init_at(&p1);
        c.write_at(&p1, "README.md", "baseline\n");
        c.git_ok(&p1, &["add", "--all"]);
        c.git_ok(&p1, &["commit", "-m", "baseline"]);
        fs::create_dir(c.root.join("queues")).unwrap();
        fs::create_dir(c.root.join("tmp")).unwrap();
        for name in ["git", "gh"] {
            fs::write(c.root.join(format!("{name}-calls")), "").unwrap();
            let tail = if name == "git" {
                format!("exec {} \"$@\"", quote(&c.git_program))
            } else {
                "exit 1".into()
            };
            let shim = c.root.join(format!("bin/{name}"));
            fs::write(
                &shim,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\n{tail}\n",
                    quote(&c.root.join(format!("{name}-calls")))
                ),
            )
            .unwrap();
            fs::set_permissions(shim, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let q = c.root.join("queues/q.toml");
        let f = c.root.join("queues/q.toml.orq");
        Self { c, p1, p2, q, f }
    }
    fn queue(
        &self,
        projects: &[(&str, &Path)],
        now: &[&str],
        next: &[&str],
        later: &[&str],
        flags: &[&str],
    ) {
        let mut s = String::new();
        for (name, path) in projects {
            s += &format!("[projects.{name}]\npath = {}\n", json!(path));
        }
        if !flags.is_empty() {
            s += &format!("[run]\nflags = {}\n", json!(flags));
        }
        s += &format!(
            "[queue]\nnow = {}\nnext = {}\nlater = {}\n",
            json!(now),
            json!(next),
            json!(later)
        );
        fs::write(&self.q, s).unwrap();
    }
    fn one(&self, now: &[&str]) {
        self.queue(&[("p1", &self.p1)], now, &[], &[], &[]);
    }
    fn item(&self, p: &Path, i: &str) {
        self.c.write_at(
            p,
            &format!("docs/items/item-{i}-w.md"),
            &format!("# Item {i}: w\n\nLane: mechanical\n"),
        );
        self.c.git_ok(p, &["add", "--all"]);
        self.c.git_ok(p, &["commit", "-m", "item"]);
    }
    fn wt(&self, p: &Path, i: &str) -> PathBuf {
        let wt = PathBuf::from(format!("{}.orq/item-{i}", p.display()));
        self.c.git_ok(
            p,
            &[
                "worktree",
                "add",
                wt.to_str().unwrap(),
                "-b",
                &format!("item/{i}-w"),
            ],
        );
        wt
    }
    fn rows(&self, p: &Path, rows: &[Value]) {
        self.c.write_at(
            p,
            ".git/orq/journal.jsonl",
            &rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
        );
    }
    fn log(&self) {
        fs::create_dir_all(self.f.join("logs")).unwrap();
        fs::write(self.f.join("logs/p1-901.log"),format!("{me} queue: starting /bin/orq run {} 901 --worktree --queue={}\n{me}: red started: codex\n{me}: a progress line\n{me} queue: pid 12 ended with exit 1\n",self.p1.display(),self.q.display(), me = me!())).unwrap();
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = self
            .c
            .clean_command(Path::new(BIN), self.q.parent().unwrap());
        cmd.env(
            "PATH",
            format!(
                "{}:{}",
                self.c.root.join("bin").display(),
                self.c.child_path()
            ),
        )
        .env("TMPDIR", self.c.root.join("tmp"))
        .env("LC_ALL", "C")
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .arg("pending")
        .args(args);
        cmd
    }
    fn pending(&self, json: bool) -> Output {
        let mut args = vec![self.q.to_str().unwrap()];
        if json {
            args.push("--json");
        }
        let out = self.command(&args).output().unwrap();
        ok(&out);
        out
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.pending(true).stdout).unwrap()
    }
    fn header(&self) -> String {
        format!("{me} pending of {}", self.q.display(), me = me!())
    }
    fn last(&self, n: usize) -> String {
        format!(
            "pending: {n} waiting for a person; {me} status {} shows the rest",
            self.q.display(),
            me = me!()
        )
    }
    fn run(&self, p: &Path, i: &str) -> String {
        format!(
            "  run: {} run {} {i} --worktree {}",
            q(BIN.canonical().to_str().unwrap()),
            q(p.to_str().unwrap()),
            q(&format!("--queue={}", self.q.display()))
        )
    }
    fn stale(&self) {
        let origin = self.c.root.join("origin.git");
        fs::create_dir(&origin).unwrap();
        self.c.git_ok(&origin, &["init", "--bare", "-b", "main"]);
        self.c.no_auto_maintenance_at(&origin);
        self.c
            .git_ok(&self.p1, &["push", origin.to_str().unwrap(), "main"]);
        self.c.git_ok(
            &self.p1,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        let up = self.c.root.join("up");
        fs::create_dir(&up).unwrap();
        self.c
            .git_ok(&up, &["clone", origin.to_str().unwrap(), "."]);
        self.c.no_auto_maintenance_at(&up);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.invalid"),
            ("commit.gpgsign", "false"),
            (
                "core.hooksPath",
                self.c.root.join("hooks").to_str().unwrap(),
            ),
        ] {
            self.c.git_ok(&up, &["config", k, v]);
        }
        self.c.git_ok(&up, &["commit", "--allow-empty", "-m", "up"]);
        self.c.git_ok(&up, &["push", "origin", "main"]);
        self.c.git_ok(
            &self.p1,
            &[
                "fetch",
                "--no-write-fetch-head",
                "--no-auto-maintenance",
                "origin",
                "+refs/heads/main:refs/remotes/origin/main",
            ],
        );
    }
}
trait Canonical {
    fn canonical(&self) -> PathBuf;
}
impl Canonical for str {
    fn canonical(&self) -> PathBuf {
        Path::new(self).canonicalize().unwrap()
    }
}

#[test] // 2
fn usage_and_repeated_json_flag() {
    let f = Fixture::new("053-usage");
    f.one(&[]);
    for args in [
        vec![],
        vec!["a", "b"],
        vec!["--bogus", f.q.to_str().unwrap()],
        vec![f.q.to_str().unwrap(), "-j"],
    ] {
        let out = f.command(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            text(&out.stderr),
            concat!(me!(), ": usage: ", me!(), " pending <file> [--json]\n")
        );
    }
    ok(&f
        .command(&[f.q.to_str().unwrap(), "--json", "--json"])
        .output()
        .unwrap());
}
#[test] // 3
fn queue_refusal_matches_queue_source_without_writes() {
    let f = Fixture::new("053-refusal");
    f.one(&[]);
    let mut bad = fs::read_to_string(&f.q).unwrap();
    bad += "\n[limits]\nsessions = 3\n";
    fs::write(&f.q, bad).unwrap();
    let b = snap(&f.c.root);
    for path in [f.c.root.join("queues/none.toml"), f.q.clone()] {
        let refusal = QueueFile::new()
            .read(&path)
            .unwrap_err()
            .refusal()
            .to_string();
        for j in [false, true] {
            let mut args = vec![path.to_str().unwrap()];
            if j {
                args.push("--json");
            }
            let out = f.command(&args).output().unwrap();
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            if j {
                assert!(out.stderr.is_empty(), "{out:?}");
                let v: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(v["schema"], concat!(json_name!(), "-error"));
                assert_eq!(v["command"], "pending");
                assert_eq!(v["text"], refusal);
            } else {
                assert!(out.stdout.is_empty());
                assert_eq!(text(&out.stderr), format!("{refusal}\n"));
            }
        }
    }
    assert!(!f.f.exists());
    assert_eq!(snap(&f.c.root), b);
}
#[test] // 4
fn fresh_and_done_items_are_absent() {
    let f = Fixture::new("053-empty");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
    }
    f.c.git_ok(&f.p1, &["branch", "item/902-w"]);
    // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
    let mut rows = pair("902", "green", "ok");
    rows.push(json!({"v":1,"kind":"merged","item":"902","at":"2026-12-10T11:00:00.000Z","pr":13,"head":"a".repeat(40),"merge_commit":"b".repeat(40),"branch":"item/902-w","lock":null}));
    f.rows(&f.p1, &rows);
    f.one(&["p1 901", "p1 902"]);
    assert_eq!(lines(&f.pending(false)), [f.header(), f.last(0)]);
    let j = f.json();
    assert_eq!(j["count"], 0);
    assert_eq!(j["entries"], json!([]));
}
#[test] // 5
fn refused_item_has_exact_text_and_evidence_paths() {
    let f = Fixture::new("053-refused");
    f.item(&f.p1, "901");
    f.rows(&f.p1, &pair("901", "red", "refused"));
    f.log();
    f.one(&["p1 901"]);
    assert_eq!(
        lines(&f.pending(false)),
        vec![
            f.header(),
            "p1/901/refused/red-1: waits for a person: red ended refused".into(),
            RERUN.into(),
            f.run(&f.p1, "901"),
            format!("  item file: {}/docs/items/item-901-w.md", f.p1.display()),
            format!("  journal: {}/.git/orq/journal.jsonl", f.p1.display()),
            format!("  log: {}/logs/p1-901.log", f.f.display()),
            f.last(1)
        ]
    );
}
#[test] // 6
fn reruns_keep_flags_attempts_and_only_existing_evidence() {
    let f = Fixture::new("053-reruns");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
    }
    let w2 = f.wt(&f.p1, "902");
    let w3 = f.wt(&f.p1, "903");
    let mut rows = pair("901", "green", "failed");
    rows.extend([
        start("902", "green", 1, T0),
        end("902", "green", 1, T0, "interrupted"),
        start("902", "green", 2, T1),
        end("902", "green", 2, T1, "interrupted"),
    ]);
    f.rows(&f.p1, &rows);
    f.queue(
        &[("p1", &f.p1)],
        &["p1 901", "p1 902", "p1 903"],
        &[],
        &[],
        &["--pack", "--ci-cap=3"],
    );
    let j = f.json();
    assert_eq!(
        ids(&j),
        [
            "p1/901/failed/green-1",
            "p1/902/two_interrupts/green-2",
            "p1/903/no_rows"
        ]
    );
    let e = &j["entries"];
    assert_eq!(
        e[0]["command"]["argv"],
        json!([
            BIN.canonical(),
            "run",
            f.p1,
            "901",
            "--worktree",
            format!("--queue={}", f.q.display()),
            "--pack",
            "--ci-cap=3"
        ])
    );
    assert_eq!(e[1]["attempt"], 2);
    assert_eq!(e[1]["phase"], "green");
    for k in ["phase", "attempt"] {
        assert!(e[2][k].is_null());
    }
    assert_eq!(e[1]["evidence"]["worktree"], json!(w2));
    assert_eq!(e[2]["evidence"]["worktree"], json!(w3));
    assert!(e[0]["evidence"]["worktree"].is_null());
    assert!(e[2]["evidence"]["item_file"].is_null());
    for entry in e.as_array().unwrap() {
        assert_eq!(entry["action"], "rerun");
        assert!(entry["evidence"]["log"].is_null());
        assert_eq!(
            entry["evidence"]["journal"],
            json!(f.p1.join(".git/orq/journal.jsonl"))
        );
    }
    assert!(lines(&f.pending(false)).contains(&(f.run(&f.p1, "901") + " --pack --ci-cap=3")));
}
#[test] // 7
fn wrong_test_requires_judgment_and_tolerates_missing_report_or_metadata() {
    let f = Fixture::new("053-wrong");
    let mut rows = vec![];
    let report =
        f.c.write_at(&f.p1, ".git/orq/items/901/wrong-test/green-1.json", "{}\n");
    for (i, t) in [
        ("901", Some("tests::a")),
        ("902", Some("tests::b")),
        ("903", None),
    ] {
        f.item(&f.p1, i);
        let mut r = end(i, "green", 1, T1, "wrong_test");
        if let Some(t) = t {
            r["wrong_test"] = json!({"test":t,"report":f.p1.join(format!(".git/orq/items/{i}/wrong-test/green-1.json"))});
        }
        rows.extend([start(i, "green", 1, T0), r]);
    }
    f.rows(&f.p1, &rows);
    f.one(&["p1 901", "p1 902", "p1 903"]);
    let ls = lines(&f.pending(false));
    let a = block(&ls, "p1/901/wrong_test/green-1");
    assert!(a.contains(&format!("  next: decide whether test tests::a is wrong; the report says why the GREEN thinks so; {REPAIR}")));
    assert!(a.contains(&"  test: tests::a".into()));
    assert!(a.contains(&format!("  wrong-test report: {}", report.display())));
    let b = block(&ls, "p1/902/wrong_test/green-1");
    assert!(b.contains(&"  test: tests::b".into()));
    assert!(!b.iter().any(|l| l.starts_with("  wrong-test report: ")));
    let c = block(&ls, "p1/903/wrong_test/green-1");
    assert!(c.contains(&format!("  next: decide whether the reported test is wrong; the log says why the GREEN thinks so; {REPAIR}")));
    assert!(!c.iter().any(|l| l.starts_with("  test: ")));
    assert!(!ls.iter().any(|l| l.starts_with("  run: ")));
    let j = f.json();
    for e in j["entries"].as_array().unwrap() {
        assert_eq!(e["action"], "judge_test");
        assert!(e["command"].is_null());
    }
    assert_eq!(j["entries"][0]["wrong_test"], "tests::a");
    assert_eq!(
        j["entries"][0]["evidence"]["wrong_test_report"],
        json!(report)
    );
    assert!(j["entries"][1]["evidence"]["wrong_test_report"].is_null());
    assert!(j["entries"][2]["wrong_test"].is_null());
}
#[test] // 8
fn pr_stage_in_now_and_next_explains_merge_then_rerun() {
    let f = Fixture::new("053-pr");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
        f.wt(&f.p1, i);
    }
    let mut rows = pair("901", "red", "ok");
    rows.extend(pair("901", "green", "ok"));
    rows.extend(pair("902", "fix", "ok"));
    f.rows(&f.p1, &rows);
    f.queue(&[("p1", &f.p1)], &["p1 901"], &["p1 902"], &[], &[]);
    let ls = lines(&f.pending(false));
    assert_eq!(
        block(&ls, "p1/901/ok_end/green-1"),
        vec![
            "p1/901/ok_end/green-1: waits for a person: green ended ok".into(),
            OK_END.into(),
            f.run(&f.p1, "901"),
            "  branches: item/901-w".into(),
            format!("  item file: {}/docs/items/item-901-w.md", f.p1.display()),
            format!("  journal: {}/.git/orq/journal.jsonl", f.p1.display()),
            format!("  worktree: {}.orq/item-901", f.p1.display())
        ]
    );
    assert_eq!(block(&ls, "p1/902/ok_end/fix-1")[1], OK_END);
    let j = f.json();
    for (n, list) in [(0, "now"), (1, "next")] {
        assert_eq!(j["entries"][n]["list"], list);
        assert_eq!(j["entries"][n]["action"], "pr_stage");
    }
}
#[test] // 9
fn branches_without_worktrees_and_old_layout_need_manual_actions() {
    let f = Fixture::new("053-branches");
    f.c.init_at(&f.p2);
    f.item(&f.p2, "951");
    f.c.git_ok(&f.p2, &["switch", "-c", "item/951-w"]);
    f.item(&f.p1, "901");
    f.c.git_ok(&f.p1, &["branch", "item/901-w"]);
    f.queue(
        &[("p1", &f.p1), ("p2", &f.p2)],
        &["p1 901", "p2 951"],
        &[],
        &[],
        &[],
    );
    assert_eq!(lines(&f.pending(false)),vec![f.header(),"p1/901/branch_exists: waits for a person: branch item/901-w exists and has no worktree".into(),concat!("  next: delete branch item/901-w once its work is merged, or start the item by hand; ", me!(), " queue never starts an item whose branch has no worktree").into(),"  branches: item/901-w".into(),format!("  item file: {}/docs/items/item-901-w.md",f.p1.display()),"p2/951/old_layout: waits for a person: branch item/951-w is checked out in the project checkout".into(),"  next: finish the work of branch item/951-w in the project checkout, then switch it back to main; the item holds the whole project until then".into(),"  branches: item/951-w".into(),format!("  item file: {}/docs/items/item-951-w.md",f.p2.display()),f.last(2)]);
    let j = f.json();
    for (n, action) in [(0, "clean_branch"), (1, "switch_back")] {
        let e = &j["entries"][n];
        assert_eq!(e["action"], action);
        assert!(e["command"].is_null());
        for (key, v) in e["evidence"].as_object().unwrap() {
            if key != "item_file" {
                assert!(v.is_null(), "{key}: {v}");
            }
        }
    }
}
#[test] // 10
fn stale_base_is_one_project_wait_only_when_it_holds_a_fresh_now_item() {
    let f = Fixture::new("053-stale");
    f.item(&f.p1, "901");
    f.stale();
    f.one(&["p1 901"]);
    assert_eq!(
        lines(&f.pending(false)),
        vec![
            f.header(),
            format!(
                "p1/stale_base: waits: stale base, main is 1 commit behind the last fetched origin/main; run git -C {} pull --ff-only",
                f.p1.display()
            ),
            "  next: fresh items of p1 wait for this pull; run the command".into(),
            format!(
                "  run: git -C {} pull --ff-only origin main",
                q(f.p1.to_str().unwrap())
            ),
            f.last(1)
        ]
    );
    let j = f.json();
    let e = &j["entries"][0];
    for k in ["item", "list", "phase", "attempt"] {
        assert!(e[k].is_null(), "{k}");
    }
    assert_eq!(e["reason"], "stale_base");
    assert_eq!(e["action"], "pull");
    assert_eq!(
        e["command"]["argv"],
        json!(["git", "-C", f.p1, "pull", "--ff-only", "origin", "main"])
    );
    assert_eq!(e["branches"], json!([]));
    for v in e["evidence"].as_object().unwrap().values() {
        assert!(v.is_null());
    }
    f.queue(&[("p1", &f.p1)], &[], &[], &["p1 901"], &[]);
    assert_eq!(lines(&f.pending(false)), [f.header(), f.last(0)]);
}
#[test] // 11
fn unread_projects_follow_item_waits_in_queue_order() {
    let f = Fixture::new("053-order");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
    }
    let mut rows = pair("902", "red", "refused");
    rows.extend(pair("901", "green", "failed"));
    f.rows(&f.p1, &rows);
    fs::create_dir(&f.p2).unwrap();
    f.queue(
        &[("p1", &f.p1), ("p2", &f.p2)],
        &["p1 902"],
        &["p1 901"],
        &["p2 951"],
        &[],
    );
    let j = f.json();
    assert_eq!(
        ids(&j),
        [
            "p1/902/refused/red-1",
            "p1/901/failed/green-1",
            "p2/project_unread"
        ]
    );
    assert_eq!(
        j["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["list"].clone())
            .collect::<Vec<_>>(),
        vec![json!("now"), json!("next"), Value::Null]
    );
    let e = &j["entries"][2];
    assert!(e["why"].as_str().unwrap().starts_with(&format!(
        "cannot be read: git rev-parse failed: {} is not the top folder of a git checkout: ",
        f.p2.display()
    )));
    assert_eq!(e["action"], "fix_project");
    assert!(e["command"].is_null());
    let ls = lines(&f.pending(false));
    let b = block(&ls, "p2/project_unread");
    assert_eq!(
        b[1],
        "  next: fix what the line above says; while a project of the file cannot be read, nothing fresh starts in any project of the file"
    );
    assert_eq!(ls.last(), Some(&f.last(3)));
    assert_eq!(fs::read_dir(&f.p2).unwrap().count(), 0);
}
#[test] // 12
fn repeated_reads_are_stable_never_write_fetch_or_call_gh_even_inside_a_session() {
    let f = Fixture::new("053-read-only");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
    }
    f.stale();
    f.rows(&f.p1, &pair("901", "red", "refused"));
    f.log();
    f.one(&["p1 901", "p1 902"]);
    let b = snap(&f.c.root);
    let a = f.pending(false);
    let a2 = f.pending(false);
    let j = f.pending(true);
    let j2 = f.pending(true);
    let session = f
        .command(&[f.q.to_str().unwrap()])
        .env("ORQ_SESSION", "053")
        .output()
        .unwrap();
    ok(&session);
    assert_eq!(
        ids(&serde_json::from_slice(&j.stdout).unwrap()),
        ["p1/901/refused/red-1", "p1/stale_base"]
    );
    assert_eq!(a.stdout, a2.stdout);
    assert_eq!(j.stdout, j2.stdout);
    assert_eq!(a.stdout, session.stdout);
    assert_eq!(snap(&f.c.root), b);
    let calls = fs::read_to_string(f.c.root.join("git-calls")).unwrap();
    for call in calls.lines() {
        assert!(
            !matches!(
                call.split_whitespace().next(),
                Some(
                    "fetch"
                        | "pull"
                        | "push"
                        | "gc"
                        | "update-ref"
                        | "update-index"
                        | "commit"
                        | "switch"
                        | "checkout"
                        | "branch"
                        | "reset"
                )
            ),
            "{call}"
        );
        for prefix in ["worktree add", "worktree remove", "worktree prune"] {
            assert!(!call.starts_with(prefix), "{call}");
        }
    }
    assert!(
        calls
            .lines()
            .filter(|l| l.starts_with("rev-parse --path-format=absolute --git-common-dir"))
            .count()
            >= 5,
        "{calls}"
    );
    assert!(fs::read(f.c.root.join("gh-calls")).unwrap().is_empty());
}

// Schema rows are data: extra fields remain compatible with version 1.
fn check_schema(v: &Value, kind: &'static str, visited: &mut BTreeSet<&'static str>) {
    let table: &[(&str, &[(&str, &str)])] = &[
        (
            "document",
            &[
                ("schema", "str"),
                ("version", "int"),
                ("file", "str"),
                ("count", "int"),
                ("entries", "[entry]"),
            ],
        ),
        (
            "entry",
            &[
                ("id", "str"),
                ("project", "str"),
                ("item", "str?"),
                ("list", "str?"),
                ("reason", "str"),
                ("phase", "str?"),
                ("attempt", "int?"),
                ("why", "str"),
                ("action", "str"),
                ("next", "str"),
                ("command", "command?"),
                ("wrong_test", "str?"),
                ("branches", "[str]"),
                ("evidence", "evidence"),
            ],
        ),
        ("command", &[("argv", "[str]"), ("text", "str")]),
        (
            "evidence",
            &[
                ("item_file", "str?"),
                ("journal", "str?"),
                ("log", "str?"),
                ("worktree", "str?"),
                ("wrong_test_report", "str?"),
            ],
        ),
    ];
    visited.insert(kind);
    let obj = v.as_object().unwrap();
    let row = table.iter().find(|r| r.0 == kind).unwrap().1;
    for (key, ty) in row {
        let x = obj
            .get(*key)
            .unwrap_or_else(|| panic!("{kind}.{key} missing"));
        if ty.ends_with('?') && x.is_null() {
            continue;
        }
        match ty.trim_end_matches('?') {
            "str" => assert!(x.is_string(), "{kind}.{key}: {x}"),
            "int" => assert!(x.is_u64(), "{kind}.{key}: {x}"),
            "[str]" => assert!(x.as_array().unwrap().iter().all(Value::is_string)),
            "[entry]" => {
                for e in x.as_array().unwrap() {
                    check_schema(e, "entry", visited);
                }
            }
            "command" => check_schema(x, "command", visited),
            "evidence" => check_schema(x, "evidence", visited),
            _ => panic!("unknown schema type"),
        }
    }
}
#[test] // 13
fn json_has_the_versioned_schema_and_lossless_command() {
    let f = Fixture::new("053-json");
    for i in ["901", "902"] {
        f.item(&f.p1, i);
    }
    f.wt(&f.p1, "902");
    let mut rows = pair("901", "red", "refused");
    rows.extend(pair("902", "red", "ok"));
    rows.extend(pair("902", "green", "ok"));
    f.rows(&f.p1, &rows);
    f.log();
    f.one(&["p1 901", "p1 902"]);
    let v = f.json();
    let mut visited = BTreeSet::new();
    check_schema(&v, "document", &mut visited);
    assert_eq!(
        visited,
        BTreeSet::from(["document", "entry", "command", "evidence"])
    );
    assert_eq!(v["schema"], concat!(json_name!(), "-pending"));
    assert_eq!(v["version"], 1);
    assert_eq!(v["file"], json!(f.q));
    assert_eq!(v["count"], 2);
    let e = &v["entries"][0];
    for (key, want) in [
        ("id", json!("p1/901/refused/red-1")),
        ("project", json!("p1")),
        ("item", json!("901")),
        ("list", json!("now")),
        ("reason", json!("refused")),
        ("phase", json!("red")),
        ("attempt", json!(1)),
        ("why", json!("waits for a person: red ended refused")),
        ("action", json!("rerun")),
        ("wrong_test", Value::Null),
        ("branches", json!([])),
    ] {
        assert_eq!(e[key], want, "{key}");
    }
    assert_eq!(
        e["command"]["text"],
        f.run(&f.p1, "901").strip_prefix("  run: ").unwrap()
    );
}
#[test] // 14
fn spaces_and_apostrophes_are_quoted_only_in_command_text() {
    let f = Fixture::new("053-quoting");
    let p = &f.c.project;
    f.c.init_at(p);
    f.item(p, "901");
    f.rows(p, &pair("901", "red", "refused"));
    f.queue(&[("p", p)], &["p 901"], &[], &[], &["--notify=/tmp/it's"]);
    let quoted = q(p.to_str().unwrap());
    assert!(quoted.starts_with('\'') && quoted.ends_with('\''));
    assert!(
        lines(&f.pending(false)).contains(&format!("{} '--notify=/tmp/it'\\''s'", f.run(p, "901")))
    );
    let j = f.json();
    assert_eq!(j["entries"][0]["command"]["argv"][2], json!(p));
    assert_eq!(j["entries"][0]["command"]["argv"][6], "--notify=/tmp/it's");
}
