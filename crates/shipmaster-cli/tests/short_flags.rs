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

#[test] // AC 26: even a flag in the item position is rejected before reads.
fn short_and_lone_dash_flags_are_usage_errors_without_running_shipcraft() {
    let temp = Temp::new("review-short-flags");
    let project = project(&temp);
    fake(&temp, "status.txt", "empty.txt", 0);
    let project_arg = project.to_str().unwrap();
    for args in [
        vec!["run", project_arg, "-h", "--dry-run"],
        vec!["run", project_arg, "002", "-x", "--dry-run"],
        vec!["run", project_arg, "-", "--dry-run"],
    ] {
        let output = invoke(&temp, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        assert!(
            text(&output.stderr).starts_with(concat!(me!(), ": usage:")),
            "{output:?}"
        );
        assert!(!temp.root.join("args").exists(), "{args:?} ran shipcraft");
    }
}

#[test] // AC 27: CLI integration and constructor normalization in one case.
fn malformed_toml_and_multiline_details_stay_in_three_line_refusals() {
    use shipmaster_adapter_shipcraft::ShipcraftCli;
    use shipmaster_core::{Refusal, ShipcraftRead, ToolError};

    let temp = Temp::new("review-refusal-lines");
    let project = project(&temp);
    fs::write(project.join(".shipcraft.toml"), "[roles").unwrap();
    fake(&temp, "status.txt", "empty.txt", 0);
    // Derive the diagnostic from the public port, so TOML wording is not frozen.
    let detail = match ShipcraftCli::new(&project).roles() {
        Err(ToolError::Failed { what, detail }) => {
            assert_eq!(what, ".shipcraft.toml");
            detail
        }
        other => panic!("expected malformed TOML diagnostic, got {other:?}"),
    };
    assert!(detail.lines().count() > 1, "expected multiline TOML detail");
    let joined = detail
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let output = invoke(
        &temp,
        &["run", project.to_str().unwrap(), "002", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let lines: Vec<_> = text(&output.stderr).lines().collect();
    assert_eq!(lines.len(), 3, "{output:?}");
    assert_eq!(lines[0], concat!(me!(), " refused: .shipcraft.toml failed"));
    assert_eq!(lines[1], format!("Why: {joined}"));
    assert!(lines[2].starts_with("Next: "));
    assert!(!temp.root.join("args").exists());

    let refusal = Refusal::new(
        me!(),
        "  failed\n\n  read  ",
        "  first part \n\n\t second part\r\n  third part  \n",
        "  fix it\n\n  retry  ",
    );
    assert_eq!(
        refusal.text(),
        concat!(
            me!(),
            " refused: failed read\nWhy: first part second part third part\nNext: fix it retry"
        )
    );
    assert_eq!(refusal.to_string(), refusal.text());
}
