include!("fixtures/me.rs");

use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const POLL: Duration = Duration::from_millis(10);
const EXIT_LIMIT: Duration = Duration::from_secs(5);

struct Case {
    root: PathBuf,
}
impl Case {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "item008-startup-{}-{}",
            std::process::id(),
            stamp.as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        Self {
            root: root.canonicalize().unwrap(),
        }
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn clean_command(program: &str, project: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        // ADR-018 decision 9: env_clear already drops XDG_DATA_HOME.
        .env("SHIPMASTER_HOME", home.with_file_name("shipmaster-home"))
        .current_dir(project)
        .stdin(Stdio::null());
    command
}

struct Guard {
    child: Child,
    project: PathBuf,
    home: PathBuf,
    reaped: bool,
}
impl Guard {
    fn start(root: &Path) -> Self {
        let project = root.join("project with spaces");
        let home = root.join("home");
        for folder in [&project, &home] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shipcraft.toml"),
            project.join(".shipcraft.toml"),
        )
        .unwrap();
        let child = clean_command(BIN, &project, &home)
            .arg("run")
            .arg(&project)
            .arg("002")
            .stdout(fs::File::create(root.join("stdout")).unwrap())
            .stderr(fs::File::create(root.join("stderr")).unwrap())
            .process_group(0)
            .spawn()
            .expect(concat!("spawn ", me!()));
        Self {
            child,
            project,
            home,
            reaped: false,
        }
    }
    fn try_wait(&mut self) -> Option<ExitStatus> {
        let status = self.child.try_wait().expect(concat!("try_wait ", me!()));
        if status.is_some() {
            self.reaped = true;
        }
        status
    }
    fn kill(&self, args: &[&str]) -> bool {
        clean_command("/bin/kill", &self.project, &self.home)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.reaped {
            self.kill(&["-s", "KILL", "--", &format!("-{}", self.child.id())]);
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[test] // AC 11, review round 2
fn startup_sigterm_never_leaves_orq_parked() {
    let case = Case::new();
    for launch in 0..1000 {
        let delay = Duration::from_micros(300 + (launch % 25) * 50);
        // Declared after Case so the child is killed and reaped before cleanup.
        let mut guard = Guard::start(&case.root.join(format!("launch-{launch}")));
        thread::sleep(delay);
        if guard.try_wait().is_some() {
            continue;
        }
        // Only signal our own, unreaped child. An exit between this check and
        // kill cannot free its pid for reuse until we reap it below.
        let sent = Instant::now();
        let delivered = guard.kill(&["-s", "TERM", &guard.child.id().to_string()]);
        if !delivered {
            // A quick refusal may have won the race before kill reached it.
            assert!(
                guard.try_wait().is_some(),
                "launch {launch}, delay {delay:?}: SIGTERM failed for a running child"
            );
            continue;
        }
        let status = loop {
            if let Some(status) = guard.try_wait() {
                break status;
            }
            assert!(
                sent.elapsed() < EXIT_LIMIT,
                "launch {launch}, delay {delay:?}: {me} still alive 5 s after SIGTERM",
                me = me!()
            );
            thread::sleep(POLL.min(EXIT_LIMIT.saturating_sub(sent.elapsed())));
        };
        let refusal = status.code() == Some(1)
            && fs::read_to_string(guard.project.parent().unwrap().join("stderr")).is_ok_and(
                |stderr| {
                    stderr.lines().count() == 3
                        && stderr
                            .lines()
                            .next()
                            .is_some_and(|line| line.starts_with(concat!(me!(), " refused:")))
                },
            );
        assert!(
            status.code() == Some(143) || status.signal() == Some(15) || refusal,
            "launch {launch}, delay {delay:?}: unexpected exit after SIGTERM: {status}"
        );
    }
}
