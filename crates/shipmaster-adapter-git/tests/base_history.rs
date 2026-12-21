#![cfg(unix)]
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use shipmaster_adapter_git::GitCli;
use shipmaster_core::{BaseHistory, ToolError};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use support::Case;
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
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn failure<T: std::fmt::Debug>(got: Result<T, ToolError>, expected: &str) {
    match got {
        Err(ToolError::Failed { what, detail }) => {
            assert_eq!(what, expected);
            assert!(detail.starts_with("exit 128: "), "{detail}");
        }
        other => panic!("expected {expected}: {other:?}"),
    }
}
#[test]
fn has_file_reads_the_tree_of_a_local_branch() {
    let c = Case::new("104-has-file");
    c.init();
    c.write("docs/item.md", "main");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "base"]);
    c.git(&["switch", "-c", "topic"]);
    c.write("topic.md", "topic");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "topic"]);
    c.write("staged.md", "staged");
    c.git(&["add", "staged.md"]);
    c.write("untracked.md", "untracked");
    let before = snap(&c.project);
    let g = GitCli::new(&c.project);
    assert_eq!(g.has_file("main", "docs/item.md"), Ok(true));
    assert_eq!(g.has_file("topic", "topic.md"), Ok(true));
    for path in [
        "topic.md",
        "staged.md",
        "untracked.md",
        "docs",
        "missing.md",
    ] {
        assert_eq!(g.has_file("main", path), Ok(false), "{path}");
    }
    failure(g.has_file("absent", "docs/item.md"), "git ls-tree");
    // An unavailable program proves validation happens before spawning git.
    let unavailable = GitCli::with_program(&c.project, &c.root.join("no-git"));
    for path in [
        "",
        "/etc/hosts",
        "../x",
        "docs/../item.md",
        "./docs/item.md",
    ] {
        assert_eq!(
            unavailable.has_file("main", path),
            Err(ToolError::Failed {
                what: "git ls-tree".into(),
                detail: format!("path \"{}\" is not inside the project", path.escape_debug()),
            })
        );
    }
    assert_eq!(snap(&c.project), before);
}
#[test]
fn commits_after_counts_the_commits_of_the_base_after_an_anchor_outside_docs() {
    let c = Case::new("104-after");
    c.init();
    c.write("code.rs", "base");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "base"]);
    let anchor = c.git(&["rev-parse", "HEAD"]);
    let g = GitCli::new(&c.project);
    let before = snap(&c.project);
    for n in [7, 12, 40] {
        assert_eq!(g.commits_after("main", &anchor[..n]), Ok(Some(0)));
    }
    assert_eq!(snap(&c.project), before);
    c.write("docs/a.md", "docs");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "docs"]);
    assert_eq!(g.commits_after("main", &anchor), Ok(Some(0)));
    c.git(&["branch", "other"]);
    c.write("code.rs", "changed");
    c.write("docs/a.md", "changed");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "mixed"]);
    c.git(&["switch", "-c", "side", &anchor]);
    c.write("side.rs", "side");
    c.git(&["add", "."]);
    c.git(&["commit", "-m", "side"]);
    let side = c.git(&["rev-parse", "HEAD"]);
    let before = snap(&c.project);
    assert_eq!(g.commits_after("main", &anchor), Ok(Some(1)));
    assert_eq!(g.commits_after("other", &anchor), Ok(Some(0)));
    for id in [side.as_str(), "deadbee", "0000000000"] {
        assert_eq!(g.commits_after("main", id), Ok(None));
    }
    let unavailable = GitCli::with_program(&c.project, &c.root.join("no-git"));
    for id in [
        "",
        "abcdef",
        "-abcdef",
        "--help",
        "HEAD",
        "abcdefg",
        "1234567..main",
        &"a".repeat(65),
    ] {
        assert_eq!(unavailable.commits_after("main", id), Ok(None), "{id}");
    }
    failure(g.commits_after("absent", &anchor), "git merge-base");
    assert_eq!(snap(&c.project), before);
}
