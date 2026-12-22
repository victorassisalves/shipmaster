//! Safety boundary for item 006 process tests; std only.
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
pub struct Case {
    pub root: PathBuf,
    pub project: PathBuf,
    pub home: PathBuf,
    pub git_program: PathBuf,
}
impl Case {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "item006-{name}-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let git_program = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|p| p.join("git"))
            .find(|p| p.is_file())
            .expect("git on PATH")
            .canonicalize()
            .unwrap();
        let c = Self {
            project: root.join("project with spaces"),
            home: root.join("home"),
            root,
            git_program,
        };
        for p in [
            &c.project,
            &c.home,
            &c.root.join("hooks"),
            &c.root.join("bin"),
            &c.root.join("tools"),
        ] {
            fs::create_dir_all(p).unwrap();
        }
        symlink(&c.git_program, c.root.join("tools/git")).unwrap();
        c
    }
    pub fn clean_command(&self, program: &Path, cwd: &Path) -> Command {
        let cwd = cwd.canonicalize().unwrap();
        assert!(
            cwd.starts_with(&self.root) && cwd != self.root,
            "process escaped test folder: {cwd:?}"
        );
        let mut cmd = Command::new(program);
        cmd.current_dir(cwd).stdin(Stdio::null());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        // Item 073: test commands start outside an orq agent session unless set explicitly.
        cmd.env_remove("ORQ_SESSION")
            .env_remove("SHIPMASTER_SESSION");
        // ADR-018 decision 9: no test child finds the real data folder.
        cmd.env("GIT_CEILING_DIRECTORIES", &self.root)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.home)
            .env("SHIPMASTER_HOME", self.root.join("shipmaster-home"))
            .env_remove("XDG_DATA_HOME");
        cmd
    }
    /// Every setup git command passes this strict-ancestor check and environment reset.
    pub fn git_at(&self, repo: &Path, args: &[&str]) -> Output {
        self.clean_command(&self.git_program, repo)
            .args(args)
            .output()
            .unwrap()
    }
    pub fn git(&self, args: &[&str]) -> String {
        self.git_ok(&self.project, args)
    }
    pub fn git_ok(&self, repo: &Path, args: &[&str]) -> String {
        let out = self.git_at(repo, args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        text(&out.stdout).trim_end_matches('\n').into()
    }
    pub fn init_at(&self, repo: &Path) {
        fs::create_dir_all(repo).unwrap();
        self.git_ok(repo, &["init", "-b", "main"]);
        assert!(
            repo.join(".git").is_dir(),
            "init must create this repository"
        );
        assert_eq!(
            Path::new(&self.git_ok(repo, &["rev-parse", "--show-toplevel"]))
                .canonicalize()
                .unwrap(),
            repo.canonicalize().unwrap(),
            "git must resolve this project before any further write"
        );
        for (key, value) in [
            ("user.name", "Item 006"),
            ("user.email", "item006@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", self.root.join("hooks").to_str().unwrap()),
        ] {
            self.git_ok(repo, &["config", key, value]);
        }
        self.no_auto_maintenance_at(repo);
    }
    /// Item 086: git's automatic maintenance stays off in this fixture repository, so no
    /// detached `git maintenance run --auto` or `git gc --auto` writes under it while a case runs.
    pub fn no_auto_maintenance_at(&self, repo: &Path) {
        for (key, value) in [("maintenance.auto", "false"), ("gc.auto", "0")] {
            self.git_ok(repo, &["config", key, value]);
        }
    }
    pub fn init(&self) {
        self.init_at(&self.project);
    }
    pub fn write_at(&self, repo: &Path, path: &str, content: &str) -> PathBuf {
        assert!(repo.starts_with(&self.root) && repo != self.root);
        let p = repo.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, content).unwrap();
        p
    }
    pub fn write(&self, path: &str, content: &str) -> PathBuf {
        self.write_at(&self.project, path, content)
    }
    pub fn baseline(&self) {
        self.init();
        for (p, s) in [
            ("a.txt", "a\n"),
            ("b c.txt", "b\n"),
            ("old.txt", "old\n"),
            (".gitignore", "ignored/\n"),
        ] {
            self.write(p, s);
        }
        self.git(&["add", "--all"]);
        self.git(&["commit", "-m", "baseline"]);
    }
    pub fn changes(&self) {
        self.write("a.txt", "changed\n");
        fs::remove_file(self.project.join("b c.txt")).unwrap();
        self.git(&["mv", "old.txt", "renamed.txt"]);
        self.write("new dir/sub/t 1.rs", "test\n");
        self.write("nl\nname", "newline\n");
        self.write("ignored/f", "ignored\n");
    }
    pub fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.join("bin").join(name);
        fs::write(
            &path,
            format!(
                "#!/bin/sh\n[ \"$(pwd -P)\" = {} ] || exit 97\n{body}\n",
                quote(&self.project)
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    pub fn child_path(&self) -> String {
        format!(
            "{}:{}:/usr/bin:/bin",
            self.root.join("bin").display(),
            self.root.join("tools").display()
        )
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).expect("remove only this case's temporary folder");
    }
}
pub fn quote(path: &Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"))
}
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .canonicalize()
        .unwrap()
}
pub fn text(b: &[u8]) -> &str {
    std::str::from_utf8(b).unwrap()
}
