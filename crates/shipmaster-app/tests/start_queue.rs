//! Item 143: start's application contract with small local programs, no hosting or agents.
#![cfg(unix)]
use shipmaster_adapter_journal::QueueLockFile;
use shipmaster_app::queue::{Started, start, started_text};
use shipmaster_app::rules::Environment;
use shipmaster_core::{QueueLock, QueueLockTake, Refusal, Timestamp};
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

struct Case {
    root: PathBuf,
    file: PathBuf,
    folder: PathBuf,
}
impl Case {
    // Give each app call its own inherited HOME without changing the test runner's env.
    fn isolated(name: &str) -> Option<Self> {
        if let Some(root) = std::env::var_os("START_QUEUE_TEST_ROOT") {
            let root = PathBuf::from(root);
            return Some(Self {
                file: root.join("queue file.toml"),
                folder: root.join("queue file.toml.orq"),
                root,
            });
        }
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("143-app-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join("home")).unwrap();
        let root = root.canonicalize().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env("START_QUEUE_TEST_ROOT", &root)
            .env("HOME", root.join("home"))
            // ADR-018 decision 9: the queue child never finds the real data folder.
            .env("SHIPMASTER_HOME", root.join("shipmaster-home"))
            .env_remove("XDG_DATA_HOME")
            .env_remove("SHIPMASTER_SESSION")
            .env_remove("ORQ_SESSION")
            .status()
            .unwrap();
        let _ = fs::remove_dir_all(root);
        assert!(status.success(), "isolated contract failed: {name}");
        None
    }
    fn setup(&self) {
        fs::write(&self.file, "[queue]\nnow = []\n").unwrap();
    }
    fn program(&self, body: &str) -> PathBuf {
        let path = self.root.join("fake queue");
        fs::write(
            &path,
            format!("#!/bin/sh\nd={}\n{body}\n", quote(&self.root)),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    fn log(&self) -> PathBuf {
        self.folder.join("queue.log")
    }
    fn start(&self, program: &Path) -> Result<Started, Refusal> {
        start(&self.file, program, &Environment::default())
    }
    fn wait(&self, name: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.root.join(name).exists() {
            assert!(Instant::now() < deadline, "missing {name}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        if let Ok(text) = fs::read_to_string(self.root.join("pid"))
            && let Ok(pid) = text.trim().parse::<u32>()
        {
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .output();
        }
    }
}
fn quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}
fn refusal(c: &Case, error: Refusal, why: &str) {
    assert_eq!(error.code(), "refused");
    assert_eq!(
        error.text(),
        format!(
            "shipmaster refused: shipmaster queue {} did not start\nWhy: {why}\nNext: read {}, fix the cause, then run shipmaster start {} again",
            c.file.display(),
            c.log().display(),
            quote(&c.file)
        )
    );
}
fn error(result: Result<Started, Refusal>) -> Refusal {
    result.unwrap_err()
}
fn child_pid(c: &Case) -> u32 {
    fs::read_to_string(c.root.join("pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}
fn started(c: &Case, pid: u32) -> Started {
    Started::Started {
        file: c.file.clone(),
        pid,
        log: c.log(),
    }
}
fn already_text(c: &Case, holder: Option<(u32, Timestamp)>) -> String {
    let file = c.file.display();
    let command = quote(&c.file);
    let head = match holder {
        Some((pid, since)) => format!(" (pid {pid}, since {since})"),
        None => String::new(),
    };
    let tail = match holder {
        Some((pid, _)) => format!(
            "run shipmaster start {command} again once that queue has ended; if pid {pid} is still that shipmaster queue (ps -p {pid}), kill -INT {pid} stops it (its children keep running)"
        ),
        None => format!("wait for that queue to end, then run shipmaster start {command} again"),
    };
    format!(
        "shipmaster start: a shipmaster queue already runs on {file}{head}\nNext: shipmaster status {command} shows each item and why it waits; if one says can start for over 2 minutes, read {file}.orq/queue.log and {file}.orq/logs/<project>-<id>.log, if they exist, for why it did not start, and fix that; a queue starts an item only once, so {tail}"
    )
}
#[test]
fn how_the_program_ends_decides_the_answer() {
    let Some(c) = Case::isolated("how_the_program_ends_decides_the_answer") else {
        return;
    };
    c.setup();
    let program = c.program(
        r#"echo $$ > "$d/pid"
printf '%s\n' "$#" "$1" "$2" "$PWD" "$GIT_TERMINAL_PROMPT" "$HOME" > "$d/saw"
cat > "$d/stdin"
ps -o pgid= -p $$ > "$d/group"
echo fake-stdout
echo fake-stderr >&2
exit 0"#,
    );
    let result = c
        .start(&program)
        .expect("exit zero means the queue did start");
    let pid = child_pid(&c);
    assert_eq!(result, started(&c, pid));
    assert_eq!(
        started_text(&result),
        format!(
            "shipmaster start: started shipmaster queue {}, pid {pid}, log {}\nNext: shipmaster status {} shows each item and why it waits",
            c.file.display(),
            c.log().display(),
            quote(&c.file)
        )
    );
    assert_eq!(
        fs::read_to_string(c.root.join("saw")).unwrap(),
        format!(
            "2\nqueue\n{}\n/\n0\n{}\n",
            c.file.display(),
            c.root.join("home").display()
        )
    );
    assert_eq!(fs::read(c.root.join("stdin")).unwrap(), b"");
    assert_eq!(
        fs::read_to_string(c.root.join("group")).unwrap().trim(),
        pid.to_string()
    );
    for (body, ending) in [("exit 3", "exit 3"), ("kill -TERM $$", "signal 15")] {
        let program = c.program(&format!("echo $$ > \"$d/pid\"\n{body}"));
        let err = error(c.start(&program));
        let pid = child_pid(&c);
        refusal(&c, err, &format!("pid {pid} ended with {ending}"));
        assert!(fs::read_to_string(c.log()).unwrap().contains(&format!(
            "shipmaster queue: pid {pid} ended with {ending}\n"
        )));
    }
    let missing = c.root.join("absent");
    let err = error(c.start(&missing));
    let io = Command::new(&missing).current_dir("/").spawn().unwrap_err();
    refusal(
        &c,
        err,
        &format!("cannot start {} in /: {io}", missing.display()),
    );
    let log = fs::read_to_string(c.log()).unwrap();
    assert!(log.contains("shipmaster start: cannot start: "));
    assert!(log.contains("fake-stdout\nfake-stderr\n"));
    assert_eq!(
        log.matches("shipmaster start: starting ").count(),
        4,
        "append, never truncate"
    );
}
#[test]
fn a_queue_that_lost_the_lock_says_who_holds_it() {
    let Some(c) = Case::isolated("a_queue_that_lost_the_lock_says_who_holds_it") else {
        return;
    };
    c.setup();
    let program = c.program(
        r#"echo $$ > "$d/pid"
touch "$d/ready"
while [ ! -e "$d/release" ]; do sleep 0.01; done
exit 3"#,
    );
    std::thread::scope(|scope| {
        let call = scope.spawn(|| c.start(&program));
        // Polling must notice an early stub refusal rather than wait for fake output.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !c.root.join("ready").exists() && !call.is_finished() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !call.is_finished(),
            "start must wait for the child's outcome"
        );
        let since = Timestamp::from_unix_millis(1796565787120);
        let lock = QueueLockFile::new(&c.folder);
        let guard = match lock.take(since).unwrap() {
            QueueLockTake::Taken(g) => g,
            other => panic!("{other:?}"),
        };
        fs::write(c.root.join("release"), "").unwrap();
        let expected = Started::AlreadyRuns {
            file: c.file.clone(),
            pid: Some(std::process::id()),
            since: Some(since),
        };
        assert_eq!(call.join().unwrap().unwrap(), expected);
        assert_eq!(
            started_text(&expected),
            already_text(&c, Some((std::process::id(), since)))
        );
        drop(guard);
    });
    fs::write(c.folder.join("queue.lock"), "garbage\n").unwrap();
    let held = File::open(c.folder.join("queue.lock")).unwrap();
    held.lock().unwrap();
    fs::remove_file(c.root.join("pid")).unwrap();
    let before = fs::read(c.log()).unwrap();
    let result = c.start(&program).unwrap();
    assert_eq!(
        result,
        Started::AlreadyRuns {
            file: c.file.clone(),
            pid: None,
            since: None
        }
    );
    assert_eq!(started_text(&result), already_text(&c, None));
    assert_eq!(fs::read(c.log()).unwrap(), before);
    assert!(
        !c.root.join("pid").exists(),
        "already running must spawn nothing"
    );
}
#[test]
fn a_queue_that_never_takes_its_lock_is_left_running() {
    let Some(c) = Case::isolated("a_queue_that_never_takes_its_lock_is_left_running") else {
        return;
    };
    c.setup();
    let program = c.program("echo $$ > \"$d/pid\"\nexec sleep 60");
    let before = Instant::now();
    let err = error(c.start(&program));
    assert!(
        before.elapsed() >= Duration::from_secs(14),
        "wait for readiness before refusing"
    );
    assert!(before.elapsed() < Duration::from_secs(22));
    c.wait("pid");
    let pid = child_pid(&c);
    refusal(
        &c,
        err,
        &format!(
            "pid {pid} still runs and did not take {}/queue.lock in 15 s",
            c.folder.display()
        ),
    );
    assert!(
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
}
