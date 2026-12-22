//! Item 068: exact refusal lines and no writes through links.
include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
#[allow(dead_code)]
#[path = "fixtures/write_set.rs"]
mod write_set;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Output;
use support::*;
fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
fn prepare(c: &Case) {
    c.init();
    for (path, content) in [
        (".shipcraft.toml", include_str!("fixtures/shipcraft.toml")),
        (
            "docs/items/item-002-rounds-and-sha.md",
            include_str!("fixtures/item-002-rounds-and-sha.md"),
        ),
        (
            ".shipcraft/briefs/red.md",
            include_str!("fixtures/brief-red.md"),
        ),
        (
            ".shipcraft/briefs/green.md",
            include_str!("fixtures/brief-green.md"),
        ),
    ] {
        c.write(path, content);
    }
    c.git(&["add", "--all"]);
    c.git(&["commit", "-m", "init"]);
    script(
        &c.root.join("bin/shipcraft"),
        "if [ \"$1\" = status ]; then\necho \"shipcraft: branch main\"\necho \"shipcraft: open locks: none\"\nfi\nexit 0",
    );
    for name in ["codex", "claude", "gh"] {
        script(
            &c.root.join("bin").join(name),
            &format!("echo {name} >> {}\nexit 97", quote(&c.root.join("ran"))),
        );
    }
    // Item 156: the tree is clean, so the checkout's checks pass before the run lock;
    // the link is what refuses the run, and a fake that ran would show a run past it.
}
fn orq(c: &Case, args: &[&str]) -> Output {
    let mut cmd = c.clean_command(
        Path::new(env!(concat!("CARGO_BIN_EXE_", me!()))),
        &c.root.join("bin"),
    );
    cmd.env("PATH", c.child_path())
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .env("LC_ALL", "C")
        .args(args);
    write_set::prepare(&mut cmd, &c.root);
    // Apple's git launcher creates xcrun_db in TMPDIR on first use. Warm the
    // real tool before the snapshot, with the same environment as the binary.
    #[cfg(target_os = "macos")]
    {
        let mut git = c.clean_command(&c.git_program, &c.root.join("bin"));
        for (key, value) in cmd.get_envs() {
            if let Some(value) = value {
                git.env(key, value);
            } else {
                git.env_remove(key);
            }
        }
        let out = git.arg("--version").output().unwrap();
        assert!(out.status.success(), "git warmup: {out:?}");
    }
    let snap = write_set::before(&cmd, &c.root, &["ran"]);
    let out = cmd.output().unwrap();
    snap.after();
    out
}
fn refused(out: &Output, message: &str) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(text(&out.stderr), message);
}
#[test]
fn symlinked_run_lock_refuses_the_run_and_keeps_the_outside_file() {
    let c = Case::new("068-run-lock");
    prepare(&c);
    let g = c.project.join(".git");
    fs::create_dir(g.join("orq")).unwrap();
    let outside = c.root.join("outside.txt");
    fs::write(&outside, "keep\n").unwrap();
    symlink("../../../outside.txt", g.join("orq/run.lock")).unwrap();
    let out = orq(&c, &["run", c.project.to_str().unwrap(), "002"]);
    refused(
        &out,
        &format!(
            "{me} refused: the run lock cannot be taken\nWhy: cannot take {}/orq/run.lock: orq/run.lock is a symlink\nNext: fix what the Why line says ({me} keeps its run lock in the checkout's git dir), then run {me} run again\n",
            g.display(),
            me = me!()
        ),
    );
    assert_eq!(fs::read(outside).unwrap(), b"keep\n");
    assert!(!g.join("orq/journal.jsonl").exists());
    assert!(!c.root.join("ran").exists());
}
#[test]
fn symlinked_journal_refuses_the_run_and_creates_nothing_outside() {
    let c = Case::new("068-journal");
    prepare(&c);
    let g = c.project.join(".git");
    fs::create_dir(g.join("orq")).unwrap();
    symlink("../../../outside.jsonl", g.join("orq/journal.jsonl")).unwrap();
    let out = orq(&c, &["run", c.project.to_str().unwrap(), "002"]);
    refused(
        &out,
        &format!(
            "{me} refused: the attempt journal cannot be opened\nWhy: cannot open {}/orq/journal.jsonl: orq/journal.jsonl is a symlink\nNext: fix what the Why line says ({me} keeps its attempt journal in the repository's git common dir), then run {me} run again\n",
            g.display(),
            me = me!()
        ),
    );
    assert!(!c.root.join("outside.jsonl").exists());
    assert_eq!(fs::read(g.join("orq/run.lock")).unwrap(), b"");
    assert!(!c.root.join("ran").exists());
}
#[test]
fn symlinked_queue_folder_refuses_orq_queue_and_orq_run_queue() {
    let c = Case::new("068-queue");
    prepare(&c);
    let queues = c.root.join("queues");
    fs::create_dir(&queues).unwrap();
    let q = queues.join("q.toml");
    fs::write(
        &q,
        format!(
            "[projects.p1]\npath = {:?}\n[queue]\nnow = []\n",
            c.project.to_str().unwrap()
        ),
    )
    .unwrap();
    let elsewhere = c.root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let f = queues.join("q.toml.orq");
    symlink("../elsewhere", &f).unwrap();
    // Run both commands before checking refusals, so both entry points are exercised at RED.
    let queue = orq(&c, &["queue", q.to_str().unwrap(), "--once"]);
    let run = orq(
        &c,
        &[
            "run",
            c.project.to_str().unwrap(),
            "002",
            &format!("--queue={}", q.display()),
        ],
    );
    refused(
        &queue,
        &format!(
            "{me} refused: the queue lock of {} cannot be taken\nWhy: queue lock failed: {} is a symlink\nNext: fix what the Why line says ({me} keeps its queue lock and its logs in {}), then run {me} queue again\n",
            q.display(),
            f.display(),
            f.display(),
            me = me!()
        ),
    );
    refused(
        &run,
        &format!(
            "{me} refused: queue folder {} cannot be used\nWhy: {} is a symlink\nNext: make {} a folder {me} can write, or run {me} run without --queue\n",
            f.display(),
            f.display(),
            f.display(),
            me = me!()
        ),
    );
    assert_eq!(fs::read_dir(elsewhere).unwrap().count(), 0);
    assert!(!c.root.join("ran").exists());
}
