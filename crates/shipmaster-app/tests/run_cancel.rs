//! Item 081: pre-cancelled runs start nothing and retain the CLI's queue lock.
use shipmaster_adapter_journal::ItemLockFiles;
use shipmaster_app::rules::{Environment, RunRequest};
use shipmaster_app::run::{RunEnd, RunOptions, check_and_prepare};
use shipmaster_core::ItemLocks;
use shipmaster_platform::Cancel;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("orq-081-{name}-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_run_cancelled_before_it_starts_runs_nothing() {
    let folder = Folder::new("plain");
    for worktree in [false, true] {
        let prepared = match check_and_prepare(
            &RunRequest {
                project: folder.0.to_str().unwrap(),
                item: "081",
                worktree,
                draft: false,
                queue: None,
                notify: None,
            },
            RunOptions::default(),
            &Environment::default(),
        ) {
            Ok(prepared) => prepared,
            Err(refusal) => panic!("preparation refused: {refusal}"),
        };
        let cancel = Cancel::new();
        cancel.cancel();
        let notices = Arc::new(AtomicUsize::new(0));
        let events = Arc::new(AtomicUsize::new(0));
        let n = Arc::clone(&notices);
        let e = Arc::clone(&events);
        let end = prepared.run_until_cancelled(
            &cancel,
            Arc::new(move |_| {
                n.fetch_add(1, SeqCst);
            }),
            Box::new(move |_| {
                e.fetch_add(1, SeqCst);
            }),
        );
        let RunEnd::Interrupted(interrupted) = end else {
            panic!("pre-cancelled run finished instead of interrupting");
        };
        assert_eq!(
            interrupted.refusal("SIGTERM"),
            Some(shipmaster_core::interrupted_refusal(
                "SIGTERM", None, None, "main"
            ))
        );
        assert_eq!(interrupted.worktree_kept(), None);
        assert_eq!(notices.load(SeqCst), 0);
        assert_eq!(events.load(SeqCst), 0);
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
    }
}

#[test]
fn a_queue_run_cancelled_before_it_starts_keeps_its_item_lock() {
    let folder = Folder::new("queue");
    let project = folder.0.join("project");
    std::fs::create_dir(&project).unwrap();
    let queue = folder.0.join("q.toml");
    std::fs::write(
        &queue,
        format!(
            "[limits]\nsessions = 1\nrunners = 1\n[projects.p1]\npath = {}\n",
            serde_json::to_string(project.to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();
    let prepared = match check_and_prepare(
        &RunRequest {
            project: project.to_str().unwrap(),
            item: "081",
            queue: Some(queue.to_str().unwrap()),
            ..RunRequest::default()
        },
        RunOptions::default(),
        &Environment::default(),
    ) {
        Ok(prepared) => prepared,
        Err(refusal) => panic!("queue preparation refused: {refusal}"),
    };
    let cancel = Cancel::new();
    cancel.cancel();
    let end = prepared.run_until_cancelled(&cancel, Arc::new(|_| {}), Box::new(|_| {}));
    let state = ItemLockFiles::new(Path::new(&format!("{}.orq", queue.display())))
        .probe("p1", "081")
        .unwrap()
        .expect("item lock file remains");
    assert!(state.held(), "cancel released the queue item lock");
    assert_eq!(
        state.holder().map(|holder| holder.pid()),
        Some(std::process::id())
    );
    assert!(matches!(end, RunEnd::Interrupted(_)));
}

#[cfg(unix)]
mod item_096 {
    use super::*;
    use shipmaster_adapter_journal::JournalFiles;
    use shipmaster_app::run::RunClock;
    use shipmaster_core::{Clock, RunLock, Timestamp};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::process::Command;
    use std::sync::{Mutex, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    fn wait_for(path: &Path) {
        let until = Instant::now() + Duration::from_secs(10);
        while !path.exists() {
            assert!(Instant::now() < until, "never reached {}", path.display());
            thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn the_run_clock_wakes_on_the_cancel() {
        let cancel = Cancel::new();
        let before = Instant::now();
        RunClock::new(cancel.clone()).sleep(Duration::from_millis(150));
        assert!(before.elapsed() >= Duration::from_millis(150));
        let clock = RunClock::new(cancel.clone());
        let (entered, ready) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            entered.send(()).unwrap();
            clock.sleep(Duration::from_secs(30));
            let _ = tx.send(());
        });
        ready.recv_timeout(Duration::from_secs(1)).unwrap();
        thread::sleep(Duration::from_millis(30));
        cancel.cancel();
        let ordinary = rx.recv_timeout(Duration::from_millis(200));
        let clock = RunClock::new(cancel);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            clock.sleep(Duration::from_secs(30));
            let _ = tx.send(());
        });
        let already = rx.recv_timeout(Duration::from_millis(50));
        assert!(ordinary.is_ok(), "clock slept on after cancel");
        assert!(already.is_ok(), "pre-cancelled clock slept");
    }

    fn quote(path: &Path) -> String {
        format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"))
    }
    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../shipmaster-cli/tests/fixtures")
            .canonicalize()
            .unwrap()
    }
    fn clean(program: &Path, project: &Path, root: &Path) -> Command {
        assert!(project.starts_with(root) && project != root);
        let mut command = Command::new(program);
        command.current_dir(project);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command
            .env_remove("ORQ_SESSION")
            .env_remove("SHIPMASTER_SESSION")
            .env("GIT_CEILING_DIRECTORIES", root)
            .env("HOME", root.join("home"))
            .env("XDG_CONFIG_HOME", root.join("home"))
            // ADR-018 decision 9: no run child finds the real data folder.
            .env("SHIPMASTER_HOME", root.join("shipmaster-home"))
            .env_remove("XDG_DATA_HOME");
        command
    }
    fn git(root: &Path, args: &[&str]) -> String {
        let out = clean(&root.join("bin/git"), &root.join("project"), root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim_end().into()
    }
    fn setup(root: &Path) {
        for dir in ["bin", "project", "home", "hooks", "tmp"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        let real_git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|p| p.join("git"))
            .find(|p| p.is_file())
            .unwrap()
            .canonicalize()
            .unwrap();
        symlink(real_git, root.join("bin/git")).unwrap();
        git(root, &["init", "-b", "main"]);
        let project = root.join("project");
        assert_eq!(
            git(root, &["rev-parse", "--show-toplevel"]),
            project.to_str().unwrap()
        );
        for (key, value) in [
            ("core.hooksPath", root.join("hooks").to_str().unwrap()),
            ("user.name", "orq test"),
            ("user.email", "orq@example.invalid"),
            ("commit.gpgsign", "false"),
            ("maintenance.auto", "false"),
            ("gc.auto", "0"),
        ] {
            git(root, &["config", key, value]);
        }
        let fixtures = fixtures();
        for (dest, src) in [
            (".shipcraft.toml", "shipcraft.toml"),
            (
                "docs/items/item-002-rounds-and-sha.md",
                "item-002-rounds-and-sha.md",
            ),
            (".shipcraft/briefs/red.md", "brief-red.md"),
            (".shipcraft/briefs/green.md", "brief-green.md"),
        ] {
            let path = project.join(dest);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(fixtures.join(src), path).unwrap();
        }
        git(root, &["add", "--all"]);
        git(root, &["commit", "-m", "baseline"]);
        let script = |name: &str, body: String| {
            let path = root.join("bin").join(name);
            fs::write(
                &path,
                format!(
                    "#!/bin/sh\n[ \"$(git rev-parse --show-toplevel)\" = {} ] || exit 97\n{body}\n",
                    quote(&project)
                ),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(
            "shipcraft",
            format!(
                "case \"$1\" in\nstatus) /bin/cat {} ;;\n*) exit 97 ;;\nesac",
                quote(&fixtures.join("status.txt"))
            ),
        );
        script(
            "codex",
            format!(
                "echo start >> {}\necho $$ > {}\nexec /bin/sleep 300",
                quote(&root.join("codex.starts")),
                quote(&root.join("ready"))
            ),
        );
        script(
            "claude",
            format!(
                "echo start >> {}\nexit 97",
                quote(&root.join("claude.starts"))
            ),
        );
        script("gh", "printf '[]\\n'".into());
        fs::write(
            root.join("q.toml"),
            format!(
                "[limits]\nsessions = 1\nrunners = 1\n[projects.p1]\npath = {}\n",
                serde_json::to_string(project.to_str().unwrap()).unwrap()
            ),
        )
        .unwrap();
    }
    // A child owns the process environment and all legacy until-exit item locks.
    fn in_child(name: &str, body: impl FnOnce(&Path)) {
        if let Some(root) = std::env::var_os("ORQ_ITEM_096_CHILD") {
            body(Path::new(&root));
            return;
        }
        let folder = Folder::new(name);
        setup(&folder.0);
        let full_name = format!("item_096::{name}");
        let output = clean(
            &std::env::current_exe().unwrap(),
            &folder.0.join("project"),
            &folder.0,
        )
        .args(["--exact", &full_name, "--nocapture"])
        .env("ORQ_ITEM_096_CHILD", &folder.0)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", folder.0.join("bin").display()),
        )
        .env("TMPDIR", folder.0.join("tmp"))
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "child failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "child ran no test: {output:?}"
        );
    }
    fn prepare(root: &Path, item: &str, queued: bool) -> shipmaster_app::run::PreparedRun {
        let project = root.join("project");
        let queue = root.join("q.toml");
        match check_and_prepare(
            &RunRequest {
                project: project.to_str().unwrap(),
                item,
                queue: queued.then(|| queue.to_str().unwrap()),
                ..RunRequest::default()
            },
            RunOptions {
                lock_ends_with_run: queued,
                ..RunOptions::default()
            },
            &Environment::default(),
        ) {
            Ok(run) => run,
            Err(error) => panic!("preparation refused: {error}"),
        }
    }
    fn held(root: &Path, item: &str) -> bool {
        ItemLockFiles::new(&root.join("q.toml.orq"))
            .probe("p1", item)
            .unwrap()
            .is_some_and(|s| s.held())
    }
    fn cancel_running(root: &Path, queued: bool) {
        let run = prepare(root, "002", queued);
        let cancel = Cancel::new();
        let token = cancel.clone();
        let late = Arc::new(AtomicUsize::new(0));
        // Serialize callback observation with the point the caller observes the return.
        let returned = Arc::new(Mutex::new(false));
        let n = Arc::clone(&late);
        let r = Arc::clone(&returned);
        let e = Arc::clone(&late);
        let er = Arc::clone(&returned);
        let ready = root.join("ready");
        let queue_root = root.to_path_buf();
        let canceller = thread::spawn(move || {
            wait_for(&ready);
            if queued {
                assert!(held(&queue_root, "002"));
            }
            let at = Instant::now();
            token.cancel();
            at
        });
        let end = run.run_until_cancelled(
            &cancel,
            Arc::new(move |_| {
                if *r.lock().unwrap() {
                    n.fetch_add(1, SeqCst);
                }
            }),
            Box::new(move |_| {
                if *er.lock().unwrap() {
                    e.fetch_add(1, SeqCst);
                }
            }),
        );
        *returned.lock().unwrap() = true;
        let at = canceller.join().unwrap();
        assert!(
            at.elapsed() < Duration::from_secs(1),
            "interrupted outcome was late"
        );
        let RunEnd::Interrupted(interrupted) = end else {
            panic!("cancelled run finished");
        };
        assert!(
            interrupted.returned_within(Duration::from_secs(5)),
            "worker did not return"
        );
        if queued {
            assert!(!held(root, "002"), "returned run held its item lock");
        }
        let journal = root.join("project/.git/orq/journal.jsonl");
        let rows: Vec<serde_json::Value> = fs::read_to_string(journal)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        let last = rows.last().unwrap();
        assert_eq!(last["kind"], "end");
        assert_eq!(last["phase"], "red");
        assert_eq!(last["result"], "interrupted");
        let second = JournalFiles::new();
        assert_eq!(
            second
                .acquire(
                    &root.join("project/.git"),
                    "002",
                    Timestamp::from_unix_millis(1)
                )
                .unwrap(),
            None
        );
        second.release();
        assert_eq!(
            fs::read_to_string(root.join("codex.starts"))
                .unwrap()
                .lines()
                .count(),
            1
        );
        assert!(!root.join("claude.starts").exists());
        thread::sleep(Duration::from_millis(100));
        assert_eq!(
            late.load(SeqCst),
            0,
            "sink called after interrupted outcome returned"
        );
    }
    #[test]
    fn a_cancelled_run_returns_and_frees_its_run_lock() {
        in_child("a_cancelled_run_returns_and_frees_its_run_lock", |root| {
            cancel_running(root, false)
        });
    }
    #[test]
    fn a_returned_run_drops_its_item_lock() {
        in_child("a_returned_run_drops_its_item_lock", |root| {
            let run = prepare(root, "077", true);
            assert!(held(root, "077"));
            assert!(matches!(
                run.run_until_cancelled(&Cancel::new(), Arc::new(|_| {}), Box::new(|_| {})),
                RunEnd::Finished(Err(_))
            ));
            assert!(!held(root, "077"), "refused run retained item lock");
            let run = prepare(root, "002", true);
            assert!(held(root, "002"));
            let cancel = Cancel::new();
            cancel.cancel();
            let end = run.run_until_cancelled(&cancel, Arc::new(|_| {}), Box::new(|_| {}));
            let RunEnd::Interrupted(interrupted) = end else {
                panic!("pre-cancelled run finished");
            };
            assert!(interrupted.returned_within(Duration::from_millis(100)));
            assert!(!held(root, "002"));
            drop(interrupted);
            cancel_running(root, true);
        });
    }
}
