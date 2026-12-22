//! ADR-018 decision 9: installation reads belong to the entry point; tests are isolated.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(rust_files(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out.sort();
    out
}
fn code(path: &Path, seen: &mut BTreeSet<PathBuf>) -> String {
    let path = path.canonicalize().unwrap();
    if !seen.insert(path.clone()) {
        return String::new();
    }
    let mut out = String::new();
    for line in fs::read_to_string(&path).unwrap().lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if (line.contains("#[path") || line.contains("include!("))
            && let Some(rel) = line.split('"').nth(1)
        {
            out.push_str(&code(&path.parent().unwrap().join(rel), seen));
        }
    }
    out
}
fn isolation(dir: &Path) -> (usize, Vec<PathBuf>) {
    let mut count = 0;
    let mut bad = Vec::new();
    for path in rust_files(dir) {
        let source = code(&path, &mut BTreeSet::new());
        if source.contains("CARGO_BIN_EXE_") {
            count += 1;
            if !source.contains("\"SHIPMASTER_HOME\"") {
                bad.push(path);
            }
        }
    }
    (count, bad)
}
fn home_reads(line: &str) -> Vec<&'static str> {
    let line = line.split("//").next().unwrap();
    ["SHIPMASTER_HOME", "XDG_DATA_HOME", "HOME"]
        .into_iter()
        .filter(|name| {
            ["var", "var_os"]
                .iter()
                .any(|f| line.contains(&format!("{f}(\"{name}\")")))
        })
        .collect()
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn every_test_that_runs_the_binary_sets_shipmaster_home() {
    let dir = std::env::temp_dir().join(format!("item153-arch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        (
            "own.rs",
            "let p = env!(\"CARGO_BIN_EXE_shipmaster\"); c.env(\"SHIPMASTER_HOME\", p);",
        ),
        ("path.rs", "#[path = \"nested.rs\"]\nmod fixture;"),
        ("nested.rs", "include!(\"own.rs\");"),
        ("comment.rs", "// env!(\"CARGO_BIN_EXE_shipmaster\")\n"),
        ("bad.rs", "let p = env!(\"CARGO_BIN_EXE_shipmaster\");"),
        (
            "comment_home.rs",
            "let p = env!(\"CARGO_BIN_EXE_shipmaster\");\n// c.env(\"SHIPMASTER_HOME\", p);",
        ),
    ] {
        fs::write(dir.join(name), text).unwrap();
    }
    let (count, bad) = isolation(&dir);
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(count, 5);
    assert_eq!(bad, [dir.join("bad.rs"), dir.join("comment_home.rs")]);
    let (count, bad) = isolation(&root().join("crates/shipmaster-cli/tests"));
    assert!(count >= 100, "too few binary test files: {count}");
    assert!(
        bad.is_empty(),
        "binary tests without SHIPMASTER_HOME: {bad:?}"
    );
}

#[test]
fn only_the_entry_point_reads_the_home_variables() {
    for (line, want) in [
        (
            "std::env::var_os(\"SHIPMASTER_HOME\")",
            vec!["SHIPMASTER_HOME"],
        ),
        ("std::env::var(\"XDG_DATA_HOME\")", vec!["XDG_DATA_HOME"]),
        ("std::env::var_os(\"HOME\")", vec!["HOME"]),
        ("// std::env::var_os(\"HOME\")", vec![]),
        ("[\"HOME\"]; std::env::var_os(name)", vec![]),
    ] {
        assert_eq!(home_reads(line), want);
    }
    let mut entry = BTreeSet::new();
    let mut bad = Vec::new();
    for e in fs::read_dir(root().join("crates")).unwrap() {
        let p = e.unwrap().path();
        let src = p.join("src");
        if !src.is_dir() {
            continue;
        }
        for file in rust_files(&src) {
            for (n, line) in fs::read_to_string(&file).unwrap().lines().enumerate() {
                for name in home_reads(line) {
                    if p.file_name().unwrap() == "shipmaster-cli" {
                        entry.insert(name);
                    } else {
                        bad.push(format!("{}:{}: {line}", file.display(), n + 1));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "home reads outside CLI: {bad:#?}");
    assert_eq!(
        entry,
        BTreeSet::from(["HOME", "SHIPMASTER_HOME", "XDG_DATA_HOME"])
    );
}
