//! Item 028 binary acceptance contract, criteria 16–29.
include!("fixtures/me.rs");

#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use serde_json::{Value, json};
use shipmaster_adapter_item_files::QueueFile;
use shipmaster_core::QueueSource;
use std::os::unix::fs::PermissionsExt;
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    process::Output,
};
use support::{Case, quote, text};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const T0: &str = "2026-12-06T14:03:07.120Z";
const T1: &str = "2026-12-06T14:03:08.120Z";
const TM: &str = "2026-12-06T14:03:06.120Z";
const SB: &str = concat!("stale base: not checked; ", me!(), " status never fetches");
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
    out.retain(|s| s.path != root.join("git-calls"));
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn hold(p: &Path) -> File {
    let f = OpenOptions::new().read(true).write(true).open(p).unwrap();
    f.try_lock().unwrap();
    f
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
        fs::write(p1.join("README.md"), "baseline\n").unwrap();
        c.git_ok(&p1, &["add", "--all"]);
        c.git_ok(&p1, &["commit", "-m", "baseline"]);
        fs::create_dir(c.root.join("queues")).unwrap();
        fs::create_dir(c.root.join("tmp")).unwrap();
        fs::write(c.root.join("git-calls"), "").unwrap();
        let shim = c.root.join("bin/git");
        fs::write(
            &shim,
            format!(
                r#"#!/bin/sh
printf '%s\n' "$*" >> {}
exec {} "$@"
"#,
                quote(&c.root.join("git-calls")),
                quote(&c.git_program)
            ),
        )
        .unwrap();
        fs::set_permissions(shim, fs::Permissions::from_mode(0o755)).unwrap();
        let q = c.root.join("queues/q.toml");
        let f = c.root.join("queues/q.toml.orq");
        Self { c, p1, p2, q, f }
    }
    fn queue(&self, second: bool, now: &[&str], next: &[&str], later: &[&str]) {
        let mut s = format!("[projects.p1]\npath = {}\n", json!(self.p1));
        if second {
            s += &format!("[projects.p2]\npath = {}\n", json!(self.p2));
        }
        s += &format!(
            "[queue]\nnow = {}\nnext = {}\nlater = {}\n",
            json!(now),
            json!(next),
            json!(later)
        );
        fs::write(&self.q, s).unwrap();
    }
    fn item(&self, i: &str, area: Option<&str>) {
        let s = format!(
            "# Item {i}: w\n\nLane: mechanical\n{}",
            area.map(|a| format!("Area: {a}\n")).unwrap_or_default()
        );
        self.c
            .write_at(&self.p1, &format!("docs/items/item-{i}-w.md"), &s);
        self.c.git_ok(&self.p1, &["add", "--all"]);
        self.c.git_ok(&self.p1, &["commit", "-m", "item"]);
    }
    fn wt(&self, i: &str) -> PathBuf {
        let path = self.c.root.join(format!("p1.orq/item-{i}"));
        self.c.git_ok(
            &self.p1,
            &[
                "worktree",
                "add",
                path.to_str().unwrap(),
                "-b",
                &format!("item/{i}-w"),
            ],
        );
        path
    }
    fn status(&self, args: &[&str]) -> Output {
        self.c
            .clean_command(Path::new(BIN), self.q.parent().unwrap())
            .arg("status")
            .args(args)
            .env("PATH", self.c.child_path())
            .env("TMPDIR", self.c.root.join("tmp"))
            .env_remove("ORQ_SESSION")
            .env_remove("SHIPMASTER_SESSION")
            .output()
            .unwrap()
    }
    fn run(&self) -> Output {
        self.status(&[self.q.to_str().unwrap()])
    }
    fn json(&self) -> Value {
        let out = self.status(&[self.q.to_str().unwrap(), "--json"]);
        ok(&out);
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn rows(&self, rows: &[Value]) {
        let p = self.p1.join(".git/orq/journal.jsonl");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, rows.iter().map(|r| format!("{r}\n")).collect::<String>()).unwrap();
    }
    fn entries(&self, want: &[&str]) {
        let out = self.run();
        ok(&out);
        let ls = lines(&out);
        assert_eq!(
            ls.iter()
                .filter(|l| l.starts_with("now ")
                    || l.starts_with("next ")
                    || l.starts_with("later "))
                .map(String::as_str)
                .collect::<Vec<_>>(),
            want
        );
    }
    fn expected(&self, middle: &[&str]) -> Vec<String> {
        let mut v = vec![format!("{me} status of {}", self.q.display(), me = me!())];
        v.extend(middle.iter().map(|l| {
            l.replace("<P1>", self.p1.to_str().unwrap())
                .replace("<P2>", self.p2.to_str().unwrap())
        }));
        v.push(SB.into());
        v
    }
    fn run_locks(&self) -> Vec<File> {
        self.item("901", None);
        let wt = self.wt("901");
        self.queue(false, &["p1 901"], &[], &[]);
        let wg = PathBuf::from(
            self.c
                .git_ok(&wt, &["rev-parse", "--path-format=absolute", "--git-dir"]),
        );
        let mut guards = vec![];
        for (dir, pid, i) in [(wg, 4343, "901"), (self.p1.join(".git"), 4444, "950")] {
            let p = dir.join("orq/run.lock");
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(
                &p,
                format!("{}\n", json!({"v":1,"pid":pid,"item":i,"since":T0})),
            )
            .unwrap();
            guards.push(hold(&p));
        }
        fs::create_dir_all(&self.f).unwrap();
        let p = self.f.join("session-1.lock");
        fs::write(
            &p,
            format!(
                "{}\n",
                json!({"v":1,"pid":std::process::id(),"session_dir":self.c.root})
            ),
        )
        .unwrap();
        guards.push(hold(&p));
        fs::write(self.f.join("runner-1.lock"), "").unwrap();
        guards
    }
    fn area_setup(&self) -> PathBuf {
        self.item("901", Some("a"));
        self.item("902", Some("a"));
        self.item("903", Some("b"));
        self.wt("901");
        let p = self.p1.join("docs/items/item-901-w.md");
        let s = fs::read_to_string(&p)
            .unwrap()
            .replace("Area: a", "Area: b");
        fs::write(p, s).unwrap();
        self.queue(false, &["p1 901", "p1 902", "p1 903"], &[], &[]);
        let l = self.f.join("items/p1-901.lock");
        fs::create_dir_all(l.parent().unwrap()).unwrap();
        fs::write(&l, item_line()).unwrap();
        l
    }
}
fn item_line() -> String {
    format!(
        "{}\n",
        json!({"v":1,"pid":4242,"project":"p1","id":"901","areas":"a","since":T0})
    )
}
fn start(i: &str, p: &str, n: u32, at: &str) -> Value {
    let mut r = json!({"v":1,"kind":"start","item":i,"phase":p,"attempt":n,"agent":if p=="red"{"codex"}else{"claude"},"model":null,"effort":null,"at":at,"pack":"none","red_commit":null,"lock":null});
    if p == "fix" {
        r["reason"] = json!("review");
        r["head"] = json!("68d2538787714139583150e290eeaac5d4742506");
    }
    r
}
fn end(i: &str, p: &str, n: u32, at: &str, result: &str) -> Value {
    json!({"v":1,"kind":"end","item":i,"phase":p,"attempt":n,"at":at,"result":result,"exit":null,"timed_out":false,"session":null,"tokens":{"input":0,"cache_read":0,"cache_write":0,"output":0,"reasoning":0},"cost_usd":null,"red_commit":null,"lock":null})
}
fn ok(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
fn lines(out: &Output) -> Vec<String> {
    assert!(out.stdout.ends_with(b"\n"));
    text(&out.stdout)
        .strip_suffix('\n')
        .unwrap()
        .split('\n')
        .map(str::to_owned)
        .collect()
}
#[test] // 16
fn status_has_its_own_usage_and_duplicate_json_is_accepted() {
    let f = Fixture::new("028-usage");
    f.queue(false, &[], &[], &[]);
    for args in [
        vec![],
        vec!["a", "b"],
        vec!["--bogus", f.q.to_str().unwrap()],
        vec![f.q.to_str().unwrap(), "-j"],
    ] {
        let out = f.status(&args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            text(&out.stderr),
            concat!(me!(), ": usage: ", me!(), " status <file> [--json]\n")
        );
    }
    ok(&f.status(&[f.q.to_str().unwrap(), "--json", "--json"]));
    let out =
        f.c.clean_command(Path::new(BIN), f.q.parent().unwrap())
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
fn queue_refusals_match_the_reader_and_create_nothing() {
    let f = Fixture::new("028-refusal");
    let missing = f.q.with_file_name("none.toml");
    for mode in 0..3 {
        let path = if mode == 0 {
            &missing
        } else {
            f.queue(false, &[], &[], &[]);
            if mode == 1 {
                let mut s = fs::read_to_string(&f.q).unwrap();
                s += "\n[limits]\nsessions = 3\n";
                fs::write(&f.q, s).unwrap();
            } else {
                fs::write(
                    &f.q,
                    format!(
                        "[projects.p2]\npath = {}\n[queue]\nnow = [\"p2 951\"]\n",
                        json!(f.c.root.join("gone"))
                    ),
                )
                .unwrap();
            }
            &f.q
        };
        let want = format!("{}\n", QueueFile::new().read(path).unwrap_err().refusal());
        for json in [false, true] {
            let mut args = vec![path.to_str().unwrap()];
            if json {
                args.push("--json");
            }
            let before = snap(&f.c.root);
            let out = f.status(&args);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            if json {
                assert!(out.stderr.is_empty(), "{out:?}");
                let v: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(v["schema"], concat!(json_name!(), "-error"));
                assert_eq!(v["command"], "status");
                assert_eq!(v["text"], want.trim_end_matches('\n'));
            } else {
                assert!(out.stdout.is_empty());
                assert_eq!(text(&out.stderr), want);
            }
            assert!(!f.f.exists());
            assert_eq!(snap(&f.c.root), before);
        }
    }
}
#[test] // 18
fn disjoint_areas_start_while_overlap_waits_without_creating_queue_folder() {
    let f = Fixture::new("028-areas");
    for (i, a) in [("901", "a"), ("902", "a"), ("903", "b")] {
        f.item(i, Some(a));
    }
    f.queue(false, &["p1 901", "p1 902", "p1 903"], &[], &[]);
    let before = snap(&f.c.root);
    let out = f.run();
    ok(&out);
    assert_eq!(
        lines(&out),
        f.expected(&[
            "limits: work in progress 0 of 2, sessions 0 of 2, runners 0 of 1",
            "project p1 <P1>: work in progress 0 of 2",
            "now p1 901: can start (fresh); areas a",
            "now p1 902: waits: shares area a with item 901; areas a",
            "now p1 903: can start (fresh); areas b"
        ])
    );
    assert!(!f.f.exists());
    assert_eq!(snap(&f.c.root), before);
    let _ = f.json();
    assert!(!f.f.exists());
    assert_eq!(snap(&f.c.root), before);
}
#[test] // 19
fn an_item_without_areas_holds_the_whole_project() {
    let f = Fixture::new("028-whole");
    f.item("901", None);
    f.item("902", Some("b"));
    f.queue(false, &["p1 901", "p1 902"], &[], &[]);
    f.entries(&[
        "now p1 901: can start (fresh); areas *",
        "now p1 902: waits: shares the whole project with item 901; areas b",
    ]);
}
#[test] // 20
fn old_layout_counts_and_holds_the_whole_project() {
    let f = Fixture::new("028-old");
    f.item("901", Some("a"));
    f.item("902", Some("b"));
    f.c.git_ok(&f.p1, &["switch", "-c", "item/901-w"]);
    f.queue(false, &["p1 901", "p1 902"], &[], &[]);
    let out = f.run();
    ok(&out);
    assert_eq!(lines(&out),f.expected(&["limits: work in progress 1 of 2, sessions 0 of 2, runners 0 of 1","project p1 <P1>: work in progress 1 of 2: 901 (*)","now p1 901: waits for a person: branch item/901-w is checked out in the project checkout; areas a","now p1 902: waits: shares the whole project with item 901; areas b"]));
}
#[test] // 21
fn recorded_areas_survive_declared_changes_only_for_matching_starts() {
    let f = Fixture::new("028-recorded");
    let l = f.area_setup();
    {
        let _held = hold(&l);
        f.entries(&[
            "now p1 901: running (pid 4242); areas b",
            "now p1 902: waits: shares area a with item 901; areas a",
            "now p1 903: can start (fresh); areas b",
        ]);
        let out = f.run();
        ok(&out);
        assert_eq!(
            lines(&out)[2],
            format!(
                "project p1 {}: work in progress 1 of 2: 901 (a)",
                f.p1.display()
            )
        );
    }
    f.rows(&[start("901", "green", 1, T1)]);
    f.entries(&[
        "now p1 901: can start (resume); areas b; last green 1 started",
        "now p1 902: waits: shares area a with item 901; areas a",
        "now p1 903: waits: shares area b with item 901; areas b",
    ]);
    let out = f.run();
    ok(&out);
    assert_eq!(
        lines(&out)[2],
        format!(
            "project p1 {}: work in progress 1 of 2: 901 (a)",
            f.p1.display()
        )
    );
    assert_eq!(fs::read_to_string(&l).unwrap(), item_line());
    drop(hold(&l));
    f.rows(&[start("901", "green", 1, TM)]);
    f.entries(&[
        "now p1 901: can start (resume); areas b; last green 1 started",
        "now p1 902: waits: shares the whole project with item 901; areas a",
        "now p1 903: waits: shares the whole project with item 901; areas b",
    ]);
    let out = f.run();
    ok(&out);
    assert_eq!(
        lines(&out)[2],
        format!(
            "project p1 {}: work in progress 1 of 2: 901 (*)",
            f.p1.display()
        )
    );
    assert_eq!(fs::read_to_string(&l).unwrap(), item_line());
    drop(hold(&l));
}
#[test] // 22
fn a_left_branch_needs_a_person_unless_the_journal_says_done() {
    let f = Fixture::new("028-branches");
    for i in ["901", "902", "903"] {
        f.item(i, None);
    }
    for b in ["item/901-w", "item/902-w"] {
        f.c.git_ok(&f.p1, &["branch", b]);
    }
    f.rows(&[
        start("902", "green", 1, T0),
        end("902", "green", 1, T1, "ok"),
        // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
        json!({"v":1,"kind":"merged","item":"902","at":"2026-12-10T11:00:00.000Z","pr":13,"head":"a".repeat(40),"merge_commit":"b".repeat(40),"branch":"item/902-w","lock":null}),
    ]);
    f.queue(false, &["p1 901", "p1 902", "p1 903"], &[], &[]);
    f.entries(&[
        "now p1 901: waits for a person: branch item/901-w exists and has no worktree; areas *",
        "now p1 902: done; areas *; last green 1 ok",
        "now p1 903: can start (fresh); areas *",
    ]);
    let out = f.run();
    ok(&out);
    assert_eq!(
        lines(&out)[2],
        format!("project p1 {}: work in progress 0 of 2", f.p1.display())
    );
}
#[test] // 23
fn refused_failed_and_wrong_test_need_a_person() {
    let f = Fixture::new("028-person");
    let mut rows = vec![];
    for (i, p, r) in [
        ("901", "red", "refused"),
        ("902", "green", "failed"),
        ("903", "red", "wrong_test"),
    ] {
        f.item(i, None);
        rows.extend([start(i, p, 1, T0), end(i, p, 1, T1, r)]);
    }
    f.rows(&rows);
    f.queue(false, &["p1 901", "p1 902", "p1 903"], &[], &[]);
    f.entries(&[
        "now p1 901: waits for a person: red ended refused; areas *; last red 1 refused",
        "now p1 902: waits for a person: green ended failed; areas *; last green 1 failed",
        "now p1 903: waits for a person: red ended wrong_test; areas *; last red 1 wrong_test",
    ]);
}
#[test] // 24
fn one_interruption_resumes_but_two_in_a_row_need_a_person() {
    let f = Fixture::new("028-interrupted");
    for i in ["901", "902"] {
        f.item(i, None);
        f.wt(i);
    }
    f.rows(&[
        start("901", "green", 1, T0),
        end("901", "green", 1, T1, "interrupted"),
        start("902", "green", 1, T0),
        end("902", "green", 1, T0, "interrupted"),
        start("902", "green", 2, T1),
        end("902", "green", 2, T1, "interrupted"),
    ]);
    f.queue(false, &["p1 901", "p1 902"], &[], &[]);
    f.entries(&["now p1 901: can start (resume); areas *; last green 1 interrupted","now p1 902: waits for a person: green was interrupted twice in a row; areas *; last green 2 interrupted"]);
    let out = f.run();
    ok(&out);
    assert_eq!(
        lines(&out)[2],
        format!(
            "project p1 {}: work in progress 2 of 2: 901 (*), 902 (*)",
            f.p1.display()
        )
    );
}
#[test] // 25
fn a_retained_worktree_after_green_or_fix_ok_needs_a_person() {
    let f = Fixture::new("028-ok-worktree");
    for i in ["901", "902"] {
        f.item(i, None);
        f.wt(i);
    }
    f.rows(&[
        start("901", "green", 1, T0),
        end("901", "green", 1, T1, "ok"),
        start("902", "fix", 1, T0),
        end("902", "fix", 1, T1, "ok"),
    ]);
    f.queue(false, &["p1 901", "p1 902"], &[], &[]);
    f.entries(&[
        "now p1 901: waits for a person: green ended ok; areas *; last green 1 ok",
        "now p1 902: waits for a person: fix ended ok; areas *; last fix 1 ok",
    ]);
}
#[test] // 26
fn run_locks_discover_items_and_slot_holders_are_shown() {
    let f = Fixture::new("028-locks");
    let _guards = f.run_locks();
    let out = f.run();
    ok(&out);
    let mut expected = f.expected(&[
        "limits: work in progress 2 of 2, sessions 1 of 2, runners 0 of 1",
        "project p1 <P1>: work in progress 2 of 2: 901 (*), 950 (*)",
        "",
        "now p1 901: running (pid 4343); areas *",
    ]);
    expected[3] = format!(
        "slot session-1: held by pid {}; session dir {}; file {}",
        std::process::id(),
        f.c.root.display(),
        f.f.join("session-1.lock").display()
    );
    assert_eq!(lines(&out), expected);
}
#[test] // 27
fn a_plain_folder_is_shown_and_makes_overall_work_in_progress_unknown() {
    let f = Fixture::new("028-unread");
    f.item("901", Some("a"));
    fs::create_dir(&f.p2).unwrap();
    f.queue(true, &["p1 901", "p2 951"], &[], &[]);
    let out = f.run();
    ok(&out);
    let ls = lines(&out);
    assert_eq!(
        ls[1],
        "limits: work in progress ? of 2, sessions 0 of 2, runners 0 of 1"
    );
    assert_eq!(
        ls[2],
        format!("project p1 {}: work in progress 0 of 2", f.p1.display())
    );
    assert!(ls[3].starts_with(&format!("project p2 {}: cannot be read: git rev-parse failed: {} is not the top folder of a git checkout: ",f.p2.display(),f.p2.display())));
    assert!(ls[3].contains("not a git repository"));
    f.entries(&[
        "now p1 901: waits: overall work in progress unknown, project p2 cannot be read; areas a",
        "now p2 951: waits: project p2 cannot be read",
    ]);
    assert_eq!(fs::read_dir(&f.p2).unwrap().count(), 0);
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
fn keys(actual: &Value, expected: &Value) {
    for (k, v) in expected.as_object().unwrap() {
        assert_eq!(&actual[k], v, "key {k}");
    }
}
#[test] // 28
fn repeated_text_and_json_keep_every_path_unchanged_and_never_fetch() {
    let f = Fixture::new("028-read-only");
    let l = f.area_setup();
    let _item = hold(&l);
    f.rows(&[start("901", "green", 1, T0)]);
    let slot = f.f.join("session-1.lock");
    fs::write(
        &slot,
        format!(
            "{}\n",
            json!({"v":1,"pid":std::process::id(),"session_dir":f.c.root})
        ),
    )
    .unwrap();
    let _slot = hold(&slot);
    fs::create_dir(&f.p2).unwrap();
    f.queue(true, &["p1 901", "p1 902", "p1 903", "p2 951"], &[], &[]);
    let origin = f.c.root.join("origin.git");
    fs::create_dir(&origin).unwrap();
    f.c.git_ok(&origin, &["init", "--bare"]);
    f.c.no_auto_maintenance_at(&origin);
    let up = f.c.root.join("up");
    f.c.init_at(&up);
    fs::write(up.join("README.md"), "up\n").unwrap();
    f.c.git_ok(&up, &["add", "--all"]);
    f.c.git_ok(&up, &["commit", "-m", "up"]);
    f.c.git_ok(
        &up,
        &["push", origin.to_str().unwrap(), "HEAD:refs/heads/main"],
    );
    f.c.git_ok(
        &f.p1,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    let before = snap(&f.c.root);
    let text1 = f.run();
    ok(&text1);
    let text2 = f.run();
    ok(&text2);
    assert_eq!(text1.stdout, text2.stdout);
    let args = [f.q.to_str().unwrap(), "--json"];
    let j1 = f.status(&args);
    ok(&j1);
    let j2 = f.status(&args);
    ok(&j2);
    assert_eq!(j1.stdout, j2.stdout);
    assert_eq!(snap(&f.c.root), before);
    let mut files: Vec<_> = fs::read_dir(f.f.join("items"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    files.sort();
    assert_eq!(files, ["p1-901.lock"]);
    assert!(!f.p1.join(".git/FETCH_HEAD").exists());
    assert_eq!(f.c.git_ok(&f.p1, &["for-each-ref", "refs/remotes"]), "");
    let calls = fs::read_to_string(f.c.root.join("git-calls")).unwrap();
    assert!(
        calls
            .lines()
            .filter(|l| l.starts_with("worktree list"))
            .count()
            >= 4,
        "{calls}"
    );
    assert!(
        calls
            .lines()
            .filter(|l| l.starts_with("for-each-ref"))
            .count()
            >= 4,
        "{calls}"
    );
    for line in calls.lines() {
        assert!(
            ![
                "fetch",
                "pull",
                "push",
                "gc",
                "status",
                "update-ref",
                "update-index",
                "commit",
                "switch",
                "checkout",
                "branch",
                "reset"
            ]
            .contains(&line.split_whitespace().next().unwrap()),
            "{line}"
        );
        assert!(
            !["worktree add", "worktree remove", "worktree prune"]
                .iter()
                .any(|prefix| line.starts_with(prefix)),
            "{line}"
        );
    }
    for out in [j1, j2] {
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let visited = check(&v);
        assert!(visited.contains("item_lock"));
        assert!(visited.contains("row"));
        let i = item_json(&v, "901");
        keys(
            &i["item_lock"],
            &json!({"path":l,"held":true,"pid":4242,"since":T0,"areas":"a"}),
        );
        keys(
            &i["last_row"],
            &json!({"kind":"start","phase":"green","attempt":1,"at":T0,"result":null}),
        );
    }
}
#[test] // 29
fn json_walks_every_schema_table_and_preserves_unknown_counts_and_discovered_items() {
    let f = Fixture::new("028-json");
    let _guards = f.run_locks();
    fs::create_dir(&f.p2).unwrap();
    f.queue(true, &["p1 901", "p2 951"], &[], &[]);
    let v = f.json();
    let visited = check(&v);
    for kind in [
        "document", "limits", "count", "project", "item", "run_lock", "slots", "slot", "entry",
    ] {
        assert!(visited.contains(kind), "never checked {kind}");
    }
    assert_eq!(v["file"], json!(f.q));
    assert_eq!(
        v["limits"],
        json!({"wip":{"used":null,"allowed":2},"sessions":{"used":1,"allowed":2},"runners":{"used":0,"allowed":1}})
    );
    for i in [0, 1] {
        assert_eq!(v["projects"][i]["stale_base"], "not_checked");
    }
    assert_eq!(v["projects"][0]["in_progress"], json!(["901", "950"]));
    assert_eq!(
        v["projects"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["901", "950"]
    );
    let i = item_json(&v, "950");
    keys(
        &i["run_lock"],
        &json!({"path":f.p1.join(".git/orq/run.lock"),"pid":4444,"item":"950","since":T0}),
    );
    assert_eq!(
        i["item_file_error"],
        "no item file docs/items/item-950-*.md"
    );
    assert!(v["projects"][1]["problem"].is_string());
    assert_eq!(v["projects"][1]["wip"], json!({"used":null,"allowed":2}));
    keys(
        &v["slots"]["sessions"][0],
        &json!({"index":1,"state":"held","pid":std::process::id(),"alive":null,"session_dir":f.c.root,"detail":null,"path":f.f.join("session-1.lock")}),
    );
    keys(
        &v["slots"]["sessions"][1],
        &json!({"index":2,"state":"free","pid":null,"path":f.f.join("session-2.lock")}),
    );
    keys(
        &v["entries"][0],
        &json!({"list":"now","project":"p1","item":"901","state":"running","start":null,"reason":null,"phase":null,"holder":null,"area":null,"text":"running (pid 4343)"}),
    );
    keys(
        &v["entries"][1],
        &json!({"state":"waits","reason":"project_unread","text":"waits: project p2 cannot be read"}),
    );
}
