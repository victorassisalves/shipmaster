include!("fixtures/me.rs");

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Temp {
    root: PathBuf,
}
impl Temp {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "item003-{name}-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self {
            root: root.canonicalize().unwrap(),
        }
    }
    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).expect("remove only this test's temporary project");
    }
}
use std::os::unix::fs::PermissionsExt;
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"))
}
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .canonicalize()
        .unwrap()
}
fn fake(temp: &Temp, stdout: &str, stderr: &str, code: i32) -> PathBuf {
    let program = temp.write("bin/shipcraft", &format!("#!/bin/sh\nprintf '%s\\n' \"$@\" >> {}\npwd -P > {}\n/bin/cat {}\n/bin/cat {} >&2\nexit {code}\n", quoted(&temp.root.join("args")), quoted(&temp.root.join("cwd")), quoted(&fixture(stdout)), quoted(&fixture(stderr))));
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}
use std::process::{Command, Output};
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
fn project(temp: &Temp) -> PathBuf {
    temp.write(
        "project with spaces/.shipcraft.toml",
        include_str!("fixtures/shipcraft.toml"),
    );
    temp.write(
        "project with spaces/docs/items/item-001-state-machine.md",
        include_str!("fixtures/item-001-state-machine.md"),
    );
    temp.write(
        "project with spaces/docs/items/item-002-rounds-and-sha.md",
        include_str!("fixtures/item-002-rounds-and-sha.md"),
    );
    temp.root.join("project with spaces")
}
fn invoke(temp: &Temp, args: &[&str]) -> Output {
    let bin = temp.root.join("bin");
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let paths = std::iter::once(bin).chain(std::env::split_paths(&inherited));
    Command::new(BIN)
        .args(args)
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("SHIPMASTER_HOME", temp.root.join("shipmaster-home"))
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap()
}
fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}
fn refusal(output: &Output, first: &str) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(text(&output.stderr).lines().next(), Some(first));
}
fn ordered(text: &str, expected: &[String]) {
    let mut lines = text.lines();
    for line in expected {
        assert!(
            lines.any(|got| got == line),
            "missing or out of order: {line:?} in {text:?}"
        );
    }
}
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn visit(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.push((path.strip_prefix(root).unwrap().to_owned(), Vec::new()));
                visit(root, &path, out);
            } else {
                out.push((
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(&path).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &mut out);
    out.sort();
    out
}

#[test] // AC 22: both flag positions, exactly status twice, no project writes.
fn live_project_prints_the_ordered_plan_with_dry_run_in_either_position() {
    let temp = Temp::new("cli-plan");
    let project = project(&temp);
    fake(&temp, "status.txt", "empty.txt", 0);
    let before = snapshot(&project);
    let project_arg = project.to_str().unwrap();
    for args in [
        vec!["run", project_arg, "002", "--dry-run"],
        vec!["run", "--dry-run", project_arg, "002"],
    ] {
        let output = invoke(&temp, &args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        ordered(
            text(&output.stdout),
            &[
                concat!(
                    me!(),
                    ": item 002: CI and review rounds, tied to the commit SHA (0.1 Pilot)"
                )
                .into(),
                format!(
                    "{me}: project {project_arg}, branch item/002-rounds-and-sha, open locks: none",
                    me = me!()
                ),
                concat!(me!(), ": lane behavior").into(),
                concat!(me!(), ": red: codex (gpt-6.1-sol, effort medium)").into(),
                concat!(me!(), ": green: claude").into(),
                concat!(me!(), ": review: codex (gpt-6.1-sol, effort medium)").into(),
                concat!(me!(), ": dry run: no session started").into(),
            ],
        );
        assert_eq!(snapshot(&project), before);
    }
    assert_eq!(
        fs::read_to_string(temp.root.join("args")).unwrap(),
        "status\nstatus\n"
    );
    let cwd = fs::read_to_string(temp.root.join("cwd")).unwrap();
    assert_eq!(
        fs::canonicalize(cwd.trim_end()).unwrap(),
        fs::canonicalize(project).unwrap()
    );
}
#[test] // AC 23: missing config precedes tool execution; tool refusal is verbatim.
fn missing_config_and_shipcraft_refusal_exit_one_without_stdout() {
    let temp = Temp::new("cli-refusals");
    let project = project(&temp);
    let config = project.join(".shipcraft.toml");
    fs::remove_file(&config).unwrap();
    // A .sc2.toml alone is not a Shipcraft project in this item.
    fs::write(
        project.join(".sc2.toml"),
        include_str!("fixtures/shipcraft.toml"),
    )
    .unwrap();
    fake(&temp, "empty.txt", "refusal.txt", 1);
    let args = ["run", project.to_str().unwrap(), "002", "--dry-run"];
    let output = invoke(&temp, &args);
    refusal(
        &output,
        &format!(
            "{me} refused: {} does not use Shipcraft (no .shipcraft.toml)",
            project.display(),
            me = me!()
        ),
    );
    assert!(!temp.root.join("args").exists());
    fs::write(config, include_str!("fixtures/shipcraft.toml")).unwrap();
    let output = invoke(&temp, &args);
    refusal(
        &output,
        include_str!("fixtures/refusal.txt").lines().next().unwrap(),
    );
    assert_eq!(text(&output.stderr), include_str!("fixtures/refusal.txt"));
    assert_eq!(
        fs::read_to_string(temp.root.join("args")).unwrap(),
        "status\n"
    );
}
#[test] // AC 23: PATH contains only an empty directory, independent of host installs.
fn missing_shipcraft_on_child_path_is_an_orq_refusal() {
    let temp = Temp::new("cli-missing-tool");
    let project = project(&temp);
    let empty = temp.root.join("empty-path");
    fs::create_dir(&empty).unwrap();
    let output = Command::new(BIN)
        .args(["run", project.to_str().unwrap(), "002", "--dry-run"])
        .env("PATH", empty)
        .env("SHIPMASTER_HOME", temp.root.join("shipmaster-home"))
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap();
    refusal(
        &output,
        concat!(me!(), " refused: shipcraft is not installed or not on PATH"),
    );
}
#[test] // AC 24 passing usage control.
fn incomplete_unknown_command_and_unknown_flag_are_usage_errors() {
    let temp = Temp::new("cli-usage");
    let project = project(&temp);
    fake(&temp, "status.txt", "empty.txt", 0);
    let project_arg = project.to_str().unwrap();
    for args in [
        vec![],
        vec!["run"],
        vec!["run", project_arg],
        vec!["frobnicate"],
        vec!["run", project_arg, "002", "--bogus"],
    ] {
        let output = invoke(&temp, &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(
            text(&output.stderr).starts_with(concat!(me!(), ": usage:")),
            "{output:?}"
        );
    }
    assert!(!temp.root.join("args").exists());
}
#[test] // AC 24 passing version control; product version is version.txt, not Cargo's.
fn version_keeps_the_existing_product_version() {
    let temp = Temp::new("cli-version");
    let output = invoke(&temp, &["--version"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(
        text(&output.stdout),
        format!(
            "{me} {}\n",
            include_str!("../../../version.txt").trim(),
            me = me!()
        )
    );
}
