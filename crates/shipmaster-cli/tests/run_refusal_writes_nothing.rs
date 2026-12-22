//! Item 156: checkout refusals leave no run lock and no journal.
include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
#[allow(dead_code)]
#[path = "fixtures/write_set.rs"]
mod write_set;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Output;
use std::process::{Child, Command};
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
            "docs/items/item-901-readme-word.md",
            include_str!("fixtures/item-901-readme-word.md"),
        ),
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
        c.write(path, content);
    }
    c.git(&["add", "--all"]);
    c.git(&["commit", "-m", "init"]);
    script(
        &c.root.join("bin/shipcraft"),
        "if [ \"$1\" = status ]; then\necho \"shipcraft: branch main\"\necho \"shipcraft: open locks: none\"\nfi\nexit 0",
    );
    for agent in ["codex", "claude"] {
        script(
            &c.root.join("bin").join(agent),
            &format!("echo {agent} >> {}\nexit 97", quote(&c.root.join("ran"))),
        );
    }
    fs::create_dir(c.root.join("tmp")).unwrap();
}
fn invoke(c: &Case, item: &str) -> Output {
    let mut cmd = c.clean_command(
        Path::new(env!(concat!("CARGO_BIN_EXE_", me!()))),
        &c.root.join("bin"),
    );
    cmd.env("PATH", c.child_path())
        .env_remove("ORQ_SESSION")
        .env_remove("SHIPMASTER_SESSION")
        .env("LC_ALL", "C")
        .args(["run", c.project.to_str().unwrap(), item]);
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
fn refused(out: &Output, first: &str) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let stderr = text(&out.stderr);
    assert_eq!(stderr.lines().count(), 3, "{stderr}");
    assert_eq!(stderr.lines().next(), Some(first), "{stderr}");
    assert!(stderr.lines().nth(1).unwrap().starts_with("Why: "));
    assert!(stderr.lines().nth(2).unwrap().starts_with("Next: "));
}
fn dirty(out: &Output) {
    refused(
        out,
        concat!(me!(), " refused: the working tree has changes"),
    );
    assert_eq!(
        text(&out.stderr),
        concat!(
            me!(),
            " refused: the working tree has changes\nWhy: ",
            me!(),
            " commits every change the RED session leaves, so the tree must be clean before it starts (1 changed path(s), the first notes.txt)\nNext: commit the changes (the item file included) or stash them on main, then run again\n"
        )
    );
}
fn no_agents(c: &Case) {
    assert!(
        !c.root.join("ran").exists(),
        "an agent ran past the refusal"
    );
}
#[test]
fn dirty_tree_refusal_leaves_no_run_lock_and_no_journal() {
    let c = Case::new("156-dirty");
    prepare(&c);
    c.write("notes.txt", "n\n");
    let out = invoke(&c, "002");
    dirty(&out);
    no_agents(&c);
    assert_eq!(c.git(&["branch", "--show-current"]), "main");
    let g = c.project.join(".git/orq");
    assert!(
        !g.join("run.lock").exists(),
        "the refusal left the run lock"
    );
    assert!(
        !g.join("journal.jsonl").exists(),
        "the refusal left the journal"
    );
    assert!(!g.exists(), "the refusal left the orq folder");
}
#[test]
fn each_refusal_before_the_branch_leaves_nothing() {
    let mut leftovers = vec![];
    for row in [
        "other branch",
        "item file not committed",
        "open lock",
        "branch exists",
    ] {
        let c = Case::new("156-checkout");
        prepare(&c);
        let mut item = "002";
        let first = match row {
            "other branch" => {
                c.git(&["switch", "-c", "elsewhere"]);
                concat!(
                    me!(),
                    " refused: shipmaster run starts from main, and elsewhere is checked out"
                )
            }
            "item file not committed" => {
                c.write(
                    "docs/items/item-903-new-word.md",
                    &include_str!("fixtures/item-901-readme-word.md").replace("901", "903"),
                );
                c.write(".git/info/exclude", "docs/items/item-903-new-word.md\n");
                item = "903";
                concat!(
                    me!(),
                    " refused: item file docs/items/item-903-new-word.md is not committed on main"
                )
            }
            "open lock" => {
                script(
                    &c.root.join("bin/shipcraft"),
                    "echo 'shipcraft: branch main'\necho 'shipcraft: open locks: .shipcraft/locks/old.json'",
                );
                concat!(
                    me!(),
                    " refused: open locks on main: .shipcraft/locks/old.json"
                )
            }
            "branch exists" => {
                c.git(&["branch", "item/002-rounds-and-sha"]);
                concat!(
                    me!(),
                    " refused: branch item/002-rounds-and-sha already exists, and main is checked out"
                )
            }
            _ => unreachable!(),
        };
        let out = invoke(&c, item);
        refused(&out, first);
        no_agents(&c);
        if c.project.join(".git/orq").exists() {
            leftovers.push(row);
        }
    }
    assert!(
        leftovers.is_empty(),
        "refusals left orq folders: {leftovers:?}"
    );
}
#[test]
fn a_held_run_lock_is_named_before_the_checkout_is_read() {
    let c = Case::new("156-held");
    prepare(&c);
    c.git(&["switch", "-c", "item/901-readme-word"]);
    c.write("README.md", "changed\n");
    let g = c.project.join(".git/orq");
    fs::create_dir(&g).unwrap();
    let pid = std::process::id();
    let bytes = format!(
        "{{\"v\":1,\"pid\":{pid},\"item\":\"901\",\"since\":\"2026-12-22T10:00:00.000Z\"}}\n"
    );
    fs::write(g.join("run.lock"), &bytes).unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(g.join("run.lock"))
        .unwrap();
    file.try_lock().unwrap();
    let out = invoke(&c, "002");
    refused(
        &out,
        &format!(
            "{me} refused: another {me} run holds this checkout (pid {pid}, item 901, since 2026-12-22T10:00:00.000Z)",
            me = me!()
        ),
    );
    assert_eq!(fs::read(g.join("run.lock")).unwrap(), bytes.as_bytes());
    assert!(!g.join("journal.jsonl").exists());
    no_agents(&c);
}
fn folder_bytes(path: &Path) -> BTreeMap<std::ffi::OsString, Vec<u8>> {
    fs::read_dir(path)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.file_name(), fs::read(e.path()).unwrap())
        })
        .collect()
}
#[test]
fn an_earlier_runs_files_are_left_as_they_were() {
    let c = Case::new("156-earlier");
    prepare(&c);
    let g = c.project.join(".git/orq");
    fs::create_dir(&g).unwrap();
    fs::write(g.join("run.lock"), b"").unwrap();
    fs::write(
        g.join("journal.jsonl"),
        include_bytes!("fixtures/journal-real.jsonl"),
    )
    .unwrap();
    c.write("notes.txt", "n\n");
    let before = folder_bytes(&g);
    let out = invoke(&c, "002");
    dirty(&out);
    assert_eq!(folder_bytes(&g), before);
    no_agents(&c);
}
#[test]
fn the_dirty_tree_is_refused_before_the_run_lock_is_made() {
    let c = Case::new("156-orq-file");
    prepare(&c);
    let g = c.project.join(".git/orq");
    fs::write(&g, b"keep this file\n").unwrap();
    c.write("notes.txt", "n\n");
    let out = invoke(&c, "002");
    dirty(&out);
    assert_eq!(fs::read(&g).unwrap(), b"keep this file\n");
    no_agents(&c);
}
struct Sleep(Child);
impl Drop for Sleep {
    fn drop(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}
#[test]
fn a_live_session_is_named_before_the_checkout_is_read() {
    let c = Case::new("156-live");
    prepare(&c);
    c.git(&["switch", "-c", "item/901-readme-word"]);
    let sleep = Sleep(
        Command::new("/bin/sleep")
            .arg("300")
            .process_group(0)
            .spawn()
            .unwrap(),
    );
    let pid = sleep.0.id();
    let g = c.project.join(".git/orq");
    fs::create_dir(&g).unwrap();
    fs::write(
        g.join("session.json"),
        format!("{{\"v\":1,\"phase\":\"red\",\"pgid\":{pid}}}\n"),
    )
    .unwrap();
    let out = invoke(&c, "002");
    refused(
        &out,
        &format!(
            "{me} refused: a session of an earlier {me} run may still run (process group {pid})",
            me = me!()
        ),
    );
    no_agents(&c);
}
