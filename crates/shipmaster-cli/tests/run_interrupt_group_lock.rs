#![cfg(unix)]
#![allow(dead_code)]
include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use support::*;
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const BRANCH: &str = "item/002-rounds-and-sha";
const LOCK: &str = ".shipcraft/locks/66a3beb6a1da.json";
const POLL: Duration = Duration::from_millis(50);
fn record(c: &Case, name: &str) -> String {
    format!(
        "printf '%s\\n' \"$@\" >> {}\n",
        quote(&c.root.join(format!("{name}.calls")))
    )
}
fn agent_record(c: &Case, name: &str) -> String {
    format!(
        "{}printf 'run\\n' >> {}\n",
        record(c, name),
        quote(&c.root.join(format!("{name}.runs")))
    )
}
fn git_guard(c: &Case) -> String {
    format!(
        "[ \"$(git rev-parse --show-toplevel)\" = {} ] || exit 97\n",
        quote(&c.project)
    )
}
fn ready(c: &Case, name: &str) -> String {
    format!(
        "printf '%s\\n' \"$$\" > {}\n",
        quote(&c.root.join(format!("{name}.ready")))
    )
}
fn waiting(c: &Case, agent: &str, ignore_term: bool) -> String {
    let setup = if ignore_term {
        "trap '' TERM\n".into()
    } else {
        format!(
            "( /bin/sleep 3; printf late > {} ) &\n",
            quote(&c.root.join(format!("{agent}.marker")))
        )
    };
    format!("{setup}{}exec /bin/sleep 300\n", ready(c, agent))
}
fn codex_result() -> String {
    format!(
        r#"out=
while [ $# -gt 0 ]; do if [ "$1" = -o ] && [ $# -gt 1 ]; then out=$2; fi; shift; done
[ -n "$out" ] || exit 97
/bin/cat {} > "$out"
/bin/cat {}
exit 0
"#,
        quote(&fixture("codex-red-last-message.txt")),
        quote(&fixture("codex-red-events.jsonl"))
    )
}
// Modes: red, green, second, status, lock. All install every fake.
fn prepare(c: &Case, mode: &str) {
    c.init();
    c.write(".shipcraft.toml", include_str!("fixtures/shipcraft.toml"));
    c.write(
        "docs/items/item-002-rounds-and-sha.md",
        include_str!("fixtures/item-002-rounds-and-sha.md"),
    );
    c.write(
        ".shipcraft/briefs/red.md",
        include_str!("fixtures/brief-red.md"),
    );
    c.write(
        ".shipcraft/briefs/green.md",
        include_str!("fixtures/brief-green.md"),
    );
    c.write(".gitignore", "ignored/\n");
    c.git(&["add", "--all"]);
    c.git(&["commit", "-m", "baseline"]);
    fs::create_dir(c.root.join("tmp")).unwrap();
    let status = if mode == "status" {
        format!("{}exec /bin/sleep 300", ready(c, "shipcraft"))
    } else {
        format!(
            "if [ -f '{LOCK}' ] && /usr/bin/cmp -s '{LOCK}' {}; then /bin/cat {}; else /bin/cat {}; fi",
            quote(&fixture("lock-open.json")),
            quote(&fixture("status-open-lock.txt")),
            quote(&fixture("status.txt"))
        )
    };
    let red = if mode == "lock" {
        format!("{}exec /bin/sleep 300", ready(c, "shipcraft"))
    } else if mode == "green" {
        format!(
            "mkdir -p '.shipcraft/locks'\n/bin/cp {} '{LOCK}'\n/bin/cat {}\n/bin/cat {} >&2",
            quote(&fixture("lock-open.json")),
            quote(&fixture("red-stdout.txt")),
            quote(&fixture("red-stderr.txt"))
        )
    } else {
        "exit 97".into()
    };
    c.script(
        "shipcraft",
        &format!(
            "{}{}case \"$1\" in\nstatus) {status} ;;\nred) {red} ;;\n*) exit 97 ;;\nesac\n",
            git_guard(c),
            record(c, "shipcraft")
        ),
    );
    let codex = if mode == "status" {
        "exit 97\n".into()
    } else {
        format!(
            "mkdir -p 'crates/demo/tests'\nprintf 'RED test\\n' > 'crates/demo/tests/red case.rs'\n{}",
            if mode == "green" || mode == "lock" {
                codex_result()
            } else {
                waiting(c, "codex", mode == "second")
            }
        )
    };
    c.script(
        "codex",
        &format!("{}{}{codex}", git_guard(c), agent_record(c, "codex")),
    );
    let claude = if mode == "green" {
        format!(
            "mkdir -p 'crates/demo/src'\nprintf 'GREEN code\\n' > 'crates/demo/src/green.rs'\n{}",
            waiting(c, "claude", false)
        )
    } else {
        "exit 97\n".into()
    };
    c.script(
        "claude",
        &format!("{}{}{claude}", git_guard(c), agent_record(c, "claude")),
    );
}
fn pid_at(path: &Path) -> Option<u32> {
    let s = fs::read_to_string(path).ok()?;
    s.strip_suffix('\n')?.parse().ok().filter(|p| *p > 1)
}
fn kill(c: &Case, args: &[&str]) -> bool {
    c.clean_command(Path::new("/bin/kill"), &c.project)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
struct Guard<'a> {
    c: &'a Case,
    child: Child,
    reaped: bool,
    agents: Vec<u32>,
    retired: Vec<u32>,
}
impl<'a> Guard<'a> {
    fn start(c: &'a Case) -> Self {
        let child = c
            .clean_command(Path::new(BIN), &c.project)
            .env("PATH", c.child_path())
            .env("TMPDIR", c.root.join("tmp"))
            .args(["run", c.project.to_str().unwrap(), "002"])
            .stdout(fs::File::create(c.root.join("stdout")).unwrap())
            .stderr(fs::File::create(c.root.join("stderr")).unwrap())
            .process_group(0)
            .spawn()
            .unwrap();
        Self {
            c,
            child,
            reaped: false,
            agents: vec![],
            retired: vec![],
        }
    }
    fn running(&mut self, label: &str) {
        match self.child.try_wait().expect(concat!("try_wait ", me!())) {
            None => {}
            Some(status) => {
                self.reaped = true;
                panic!("{label}: {me} exited early: {status}", me = me!());
            }
        }
    }
    fn ready(&mut self, name: &str) -> u32 {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.running(name);
            if let Some(pid) = pid_at(&self.c.root.join(format!("{name}.ready"))) {
                if name != "shipcraft" {
                    self.agents.push(pid);
                }
                return pid;
            }
            assert!(Instant::now() < deadline, "{name}: ready deadline");
            thread::sleep(POLL);
        }
    }
    fn signal(&mut self, signal: &str, group: bool) {
        self.running(signal);
        let pid = self.child.id();
        let target = if group {
            format!("-{pid}")
        } else {
            pid.to_string()
        };
        let args = if group {
            vec!["-s", signal, "--", &target]
        } else {
            vec!["-s", signal, &target]
        };
        assert!(kill(self.c, &args), "send {signal}");
    }
    fn finish(
        &mut self,
        deadline: Instant,
        kill_own_group: bool,
    ) -> (ExitStatus, String, String, Instant) {
        let status = loop {
            if let Some(status) = self.child.try_wait().expect(concat!("try_wait ", me!())) {
                self.reaped = true;
                // The no-session fake still owns this group: kill before any assertion.
                if kill_own_group {
                    kill(
                        self.c,
                        &["-s", "KILL", "--", &format!("-{}", self.child.id())],
                    );
                }
                break status;
            }
            assert!(Instant::now() < deadline, "{me} exit deadline", me = me!());
            thread::sleep(POLL);
        };
        let exited = Instant::now();
        // Files avoid waiting on pipes still held by an orphan in a failing RED.
        let stdout = fs::read_to_string(self.c.root.join("stdout")).unwrap();
        let stderr = fs::read_to_string(self.c.root.join("stderr")).unwrap();
        (status, stdout, stderr, exited)
    }
    fn gone(&mut self, pid: u32, exited: Instant) {
        loop {
            if !kill(self.c, &["-0", &pid.to_string()]) {
                self.agents.retain(|p| *p != pid);
                self.retired.push(pid);
                return;
            }
            assert!(
                exited.elapsed() < Duration::from_secs(5),
                "agent pid {pid} remains"
            );
            thread::sleep(POLL);
        }
    }
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if !self.reaped {
            kill(
                self.c,
                &["-s", "KILL", "--", &format!("-{}", self.child.id())],
            );
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        // Also discover a ready record written just as a readiness assertion failed.
        for name in ["codex", "claude"] {
            if let Some(pid) = pid_at(&self.c.root.join(format!("{name}.ready")))
                && !self.retired.contains(&pid)
                && !self.agents.contains(&pid)
            {
                self.agents.push(pid);
            }
        }
        for pid in &self.agents {
            kill(self.c, &["-s", "KILL", "--", &format!("-{pid}")]);
        }
    }
}
fn red_lines() -> Vec<String> {
    vec![
        concat!(
            me!(),
            ": item 002: CI and review rounds, tied to the commit SHA (0.1 Pilot)"
        )
        .into(),
        format!("{me}: branch {BRANCH} created from main", me = me!()),
        concat!(me!(), ": red started: codex (gpt-6.1-sol, effort medium)").into(),
        concat!(me!(), ": red ended: exit 0").into(),
        format!("{me}: shipcraft red: locked {LOCK}", me = me!()),
        concat!(me!(), ": commit: test: RED for item 002").into(),
        format!("{me}: red committed: lock {LOCK}", me = me!()),
    ]
}
fn stdout_lines(n: usize) -> String {
    format!("{}\n", red_lines()[..n].join("\n"))
}
fn refusal(signal: &str, session: Option<(&str, &str)>, branch: bool) -> String {
    let why = match session {
        Some((phase, agent)) => format!(
            "{me} got {signal} during the {phase} session ({agent}) and stopped that session's process group",
            me = me!()
        ),
        None => format!("{me} got {signal} while no agent session ran", me = me!()),
    };
    let next = if branch {
        format!(
            "set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH} to start over (this drops any commit on {BRANCH}), or finish the item by hand on {BRANCH}"
        )
    } else {
        concat!(
            "run ",
            me!(),
            " run again; if it refuses because the item's branch exists, follow its Next line"
        )
        .into()
    };
    format!(
        "{me} refused: {me} run was interrupted\nWhy: {why}\nNext: {next}\n",
        me = me!()
    )
}
fn calls(c: &Case) -> String {
    fs::read_to_string(c.root.join("shipcraft.calls")).unwrap()
}
fn porcelain(c: &Case, expected: &[u8], label: &str) {
    let out = c.git_at(
        &c.project,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    );
    assert!(out.status.success(), "{label}: {out:?}");
    assert_eq!(out.stdout, expected, "{label}");
}
fn red_interrupt(signal: &str, code: i32, group: bool) {
    let c = Case::new(signal);
    prepare(&c, "red");
    let mut guard = Guard::start(&c);
    let pid = guard.ready("codex");
    let deadline = Instant::now() + Duration::from_secs(15);
    guard.signal(signal, group);
    let (status, stdout, stderr, exited) = guard.finish(deadline, false);
    assert_eq!(status.code(), Some(code), "{signal}");
    assert_eq!(stdout, stdout_lines(3), "{signal}");
    assert_eq!(
        stderr,
        refusal(&format!("SIG{signal}"), Some(("red", "codex")), true),
        "{signal}"
    );
    guard.gone(pid, exited);
    thread::sleep(Duration::from_secs(5).saturating_sub(exited.elapsed()));
    assert!(!c.root.join("codex.marker").exists(), "{signal}");
    assert_eq!(c.git(&["branch", "--show-current"]), BRANCH, "{signal}");
    assert_eq!(
        c.git(&["rev-list", "--count", "main..HEAD"]),
        "0",
        "{signal}"
    );
    porcelain(&c, b"?? crates/demo/tests/red case.rs\0", signal);
    assert_eq!(calls(&c), "status\n", "{signal}");
    assert!(!c.root.join("claude.runs").exists(), "{signal}");
    assert!(
        fs::read_dir(c.root.join("tmp")).unwrap().next().is_none(),
        "{signal}: output folder remains"
    );
}
#[test]
fn a_group_sigint_during_shipcraft_red_ends_the_red_attempt_interrupted() {
    let mut results = vec![];
    for n in 0..20 {
        let c = Case::new(&format!("096-group-{n}"));
        prepare(&c, "lock");
        let mut guard = Guard::start(&c);
        guard.ready("shipcraft");
        guard.signal("INT", true);
        let (status, _, stderr, _) = guard.finish(Instant::now() + Duration::from_secs(3), true);
        assert_eq!(status.code(), Some(130), "run {n}");
        assert_eq!(stderr, refusal("SIGINT", None, true), "run {n}");
        let rows: Vec<serde_json::Value> =
            fs::read_to_string(c.project.join(".git/orq/journal.jsonl"))
                .unwrap()
                .lines()
                .map(|s| serde_json::from_str(s).unwrap())
                .collect();
        let last = rows
            .iter()
            .rev()
            .find(|row| row["kind"] == "end" && row["phase"] == "red")
            .expect("RED end row");
        results.push(last["result"].as_str().unwrap().to_owned());
    }
    println!("item 096 group SIGINT, last RED end rows: {results:?}");
    assert!(results.iter().all(|r| r == "interrupted"), "{results:?}");
}

// Order the two deliveries to reproduce the child's end winning the group-signal race.
fn child_signal_first(signal: &str, code: i32, deliver_to_run: bool) {
    let c = Case::new(&format!("159-{signal}-{deliver_to_run}"));
    prepare(&c, "lock");
    let mut guard = Guard::start(&c);
    let pid = guard.ready("shipcraft");
    let started = Instant::now();
    assert!(kill(&c, &["-s", signal, &pid.to_string()]));
    if deliver_to_run {
        thread::sleep(Duration::from_millis(200));
        // Do not reap or require liveness here: the old implementation may already exit.
        let _ = kill(&c, &["-s", signal, &guard.child.id().to_string()]);
    }
    let bound = shipmaster_adapter_shipcraft::SIGNAL_GRACE + Duration::from_secs(5);
    let (status, stdout, stderr, _) = guard.finish(started + bound, true);
    let rows: Vec<serde_json::Value> = fs::read_to_string(c.project.join(".git/orq/journal.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let last = rows
        .iter()
        .rev()
        .find(|row| row["kind"] == "end" && row["phase"] == "red")
        .expect("RED end row");
    assert_eq!(
        last["result"],
        if deliver_to_run {
            "interrupted"
        } else {
            "refused"
        }
    );
    assert_eq!(status.code(), Some(code));
    assert_eq!(stdout, stdout_lines(4));
    if deliver_to_run {
        assert_eq!(stderr, refusal(&format!("SIG{signal}"), None, true));
    } else {
        assert_eq!(
            stderr,
            format!(
                "{me} refused: shipcraft red failed\nWhy: ended by a signal; stderr:\nNext: set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D {BRANCH} to start over (this drops any commit on {BRANCH}), or finish the item by hand on {BRANCH}\n",
                me = me!()
            )
        );
        assert!(started.elapsed() < bound);
    }
}

#[test]
fn a_group_sigint_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted()
{
    child_signal_first("INT", 130, true);
}
#[test]
fn a_group_sigterm_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted()
 {
    child_signal_first("TERM", 143, true);
}
#[test]
fn a_group_sighup_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted()
{
    child_signal_first("HUP", 129, true);
}
#[test]
fn shipcraft_red_ended_by_a_sigint_the_run_never_gets_is_still_refused() {
    child_signal_first("INT", 1, false);
}
