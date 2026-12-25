//! Snapshot oracle for spec-04's write set (item 067).
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    File(Vec<u8>, SystemTime),
    Folder,
    Link(PathBuf),
}
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    mode: u32,
    kind: Kind,
}
type Tree = BTreeMap<PathBuf, Entry>;

fn side(root: &Path) -> PathBuf {
    suffix(root, ".write-set")
}
fn suffix(path: &Path, tail: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(tail);
    name.into()
}
fn env(cmd: &Command, name: &str) -> Option<OsString> {
    cmd.get_envs()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.map(OsString::from))
}
pub fn prepare(cmd: &mut Command, root: &Path) {
    for (name, child) in [("TMPDIR", "tmp"), ("HOME", "home")] {
        if !cmd.get_envs().any(|(key, _)| key == name) {
            cmd.env(name, side(root).join(child));
        }
        if let Some(value) = env(cmd, name) {
            fs::create_dir_all(value).unwrap();
        }
    }
    // ADR-018 decision 9: no test child finds the real data folder.
    if !cmd.get_envs().any(|(key, _)| key == "SHIPMASTER_HOME") {
        cmd.env("SHIPMASTER_HOME", side(root).join("shipmaster-home"));
    }
    cmd.env_remove("XDG_DATA_HOME");
    if let Some(home) = env(cmd, "HOME") {
        let config = Path::new(&home).join(".gitconfig");
        if !config.exists() {
            fs::write(config, "[maintenance]\n\tauto = false\n[gc]\n\tauto = 0\n").unwrap();
        }
    }
}
fn walk(path: &Path, tree: &mut Tree) -> io::Result<()> {
    let result = (|| {
        let m = fs::symlink_metadata(path)?;
        let kind = if m.file_type().is_symlink() {
            Kind::Link(fs::read_link(path)?)
        } else if m.is_dir() {
            Kind::Folder
        } else {
            Kind::File(fs::read(path)?, m.modified()?)
        };
        let folder = kind == Kind::Folder;
        tree.insert(
            path.into(),
            Entry {
                mode: m.permissions().mode(),
                kind,
            },
        );
        if folder {
            for entry in fs::read_dir(path)? {
                match entry {
                    Ok(entry) => walk(&entry.path(), tree)?,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    })();
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            tree.retain(|p, _| !p.starts_with(path));
            Ok(())
        }
        other => other,
    }
}
fn snapshot(root: &Path) -> Tree {
    let mut tree = Tree::new();
    walk(root, &mut tree).unwrap();
    walk(&side(root), &mut tree).unwrap();
    tree
}
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part.as_os_str()),
        }
    }
    out
}
// '*' matches within one component; '**' matches zero or more components.
fn part_matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((&b'*', rest)) => (0..=name.len()).any(|n| part_matches(rest, &name[n..])),
        Some((first, rest)) => name.first() == Some(first) && part_matches(rest, &name[1..]),
    }
}
fn matches(pattern: &[&[u8]], name: &[&[u8]], ancestor: bool) -> bool {
    if name.is_empty() && ancestor {
        return true;
    }
    match pattern.split_first() {
        None => name.is_empty(),
        Some((&b"**", rest)) => (0..=name.len()).any(|n| matches(rest, &name[n..], ancestor)),
        Some((first, rest)) => {
            !name.is_empty() && part_matches(first, name[0]) && matches(rest, &name[1..], ancestor)
        }
    }
}
fn permitted(pattern: &Path, path: &Path, folder: bool) -> bool {
    let p: Vec<_> = pattern
        .components()
        .map(|c| c.as_os_str().as_encoded_bytes())
        .collect();
    let n: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().as_encoded_bytes())
        .collect();
    matches(&p, &n, folder)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    Read,
    Main,
    Draft,
    Worktree,
    Queue,
}

pub struct Snap {
    root: PathBuf,
    tree: Tree,
    args: Vec<String>,
    allowed: Vec<PathBuf>,
    harness: Vec<PathBuf>,
}
pub fn before(cmd: &Command, root: &Path, harness: &[&str]) -> Snap {
    let tree = snapshot(root);
    for (path, entry) in &tree {
        if path.starts_with(root)
            && let Kind::Link(target) = &entry.kind
        {
            let resolved = normalize(&path.parent().unwrap().join(target));
            let executable = fs::metadata(&resolved)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
            assert!(
                resolved.starts_with(root) || resolved.starts_with(side(root)) || executable,
                "write set: {} points outside the case folder",
                path.strip_prefix(root).unwrap_or(path).display()
            );
        }
    }
    let args: Vec<_> = cmd
        .get_args()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let lane = match args.first().map(String::as_str) {
        Some("run") if has("--dry-run") => Lane::Read,
        Some("run") if has("--worktree") => Lane::Worktree,
        Some("run") if has("--draft") => Lane::Draft,
        Some("run") => Lane::Main,
        Some("queue") => Lane::Queue,
        _ => Lane::Read,
    };
    let mut allowed = vec![];
    if lane == Lane::Queue
        && let Some(home) = env(cmd, "HOME")
    {
        allowed.push(Path::new(&home).join(".shipmaster"));
        allowed.push(Path::new(&home).join(".shipmaster/queues"));
    }

    if lane != Lane::Read {
        let projects: Vec<_> = tree
            .iter()
            .filter(|(p, e)| p.file_name().is_some_and(|s| s == ".git") && e.kind == Kind::Folder)
            .map(|(p, _)| p.parent().unwrap().to_path_buf())
            .collect();
        for project in projects {
            let git = project.join(".git");
            for tail in [
                "objects/**",
                "refs/heads/item/**",
                "logs/refs/heads/item/**",
                "packed-refs",
                "refs/stash",
                "logs/refs/stash",
                "orq/journal.jsonl",
                "orq/items/*/packs/**",
                "orq/items/*/wrong-test/**",
                "orq/items/*/draft/**",
            ] {
                allowed.push(git.join(tail));
            }
            if matches!(lane, Lane::Main | Lane::Draft) {
                // Match working-tree entries separately so .git is never included.
                for tail in [
                    "index",
                    "HEAD",
                    "ORIG_HEAD",
                    "COMMIT_EDITMSG",
                    "AUTO_MERGE",
                    "logs/HEAD",
                    "orq/run.lock",
                    "orq/session.json",
                    "orq/session.json.tmp",
                ] {
                    allowed.push(git.join(tail));
                }
            }
            let orq = suffix(&project, ".orq");
            let mut prefixes = vec![];
            if matches!(lane, Lane::Worktree | Lane::Queue) {
                prefixes.push("item-*");
            }
            if lane == Lane::Draft || (lane == Lane::Worktree && has("--draft")) {
                prefixes.push("draft-*");
            }
            for prefix in prefixes {
                allowed.push(orq.clone());
                allowed.push(orq.join(prefix).join("**"));
                if let Ok(resolved) = orq.canonicalize() {
                    allowed.push(resolved.clone());
                    allowed.push(resolved.join(prefix).join("**"));
                }
                allowed.push(git.join("worktrees"));
                allowed.push(git.join("worktrees").join(prefix).join("**"));
            }
            if lane == Lane::Queue {
                allowed.push(git.join("orq/queue-project.lock"));
                allowed.push(git.join("refs/remotes/origin/main"));
                allowed.push(git.join("logs/refs/remotes/origin/main"));
            }
        }
        if let Some(tmp) = env(cmd, "TMPDIR") {
            for pattern in ["orq-codex-*/**", "orq-pr-body-*/**"] {
                allowed.push(Path::new(&tmp).join(pattern));
            }
        }
        let queue = if lane == Lane::Queue {
            args.get(1).map(String::as_str)
        } else {
            args.iter().find_map(|a| a.strip_prefix("--queue="))
        };
        if let Some(queue) = queue {
            let queue = cmd.get_current_dir().unwrap_or(root).join(queue);
            allowed.push(suffix(&normalize(&queue), ".orq").join("**"));
        }
    }
    Snap {
        root: root.into(),
        tree,
        args,
        allowed,
        harness: harness.iter().map(|p| root.join(p)).collect(),
    }
}
impl Snap {
    pub fn after(self) {
        let after = snapshot(&self.root);
        let paths: BTreeSet<_> = self.tree.keys().chain(after.keys()).collect();
        let mut unexpected = vec![];
        for path in paths {
            let old = self.tree.get(path);
            let new = after.get(path);
            if old == new
                || matches!((old, new), (Some(Entry { kind: Kind::Link(a), .. }), Some(Entry { kind: Kind::Link(b), .. })) if a == b)
            {
                continue;
            }
            let folder = (old.is_none() || new.is_none())
                && old.or(new).is_some_and(|e| e.kind == Kind::Folder);
            let main = self.args.first().is_some_and(|a| a == "run")
                && !self
                    .args
                    .iter()
                    .any(|a| a == "--dry-run" || a == "--worktree");
            let working_file = main
                && self.tree.iter().any(|(g, e)| {
                    g.file_name().is_some_and(|s| s == ".git")
                        && e.kind == Kind::Folder
                        && path.starts_with(g.parent().unwrap())
                        && !path.starts_with(g)
                });
            if working_file
                || self.harness.iter().any(|p| permitted(p, path, folder))
                || self.allowed.iter().any(|p| permitted(p, path, folder))
            {
                continue;
            }
            unexpected.push(
                path.strip_prefix(&self.root)
                    .unwrap_or(path)
                    .display()
                    .to_string(),
            );
        }
        fs::remove_dir_all(side(&self.root))
            .or_else(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e)
                }
            })
            .unwrap();
        assert!(
            unexpected.is_empty(),
            "write set: {me} {} wrote outside spec-04's list: {}",
            self.args.join(" "),
            unexpected.join(", "),
            me = me!()
        );
    }
}
impl Drop for Snap {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(side(&self.root));
    }
}
