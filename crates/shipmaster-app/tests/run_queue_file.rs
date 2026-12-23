//! Item 161: a bare run --queue resolves only the installation file.
use shipmaster_app::find::{HomeVars, run_queue};
use shipmaster_core::refusal_code::INSTALLATION_QUEUE_MISSING;
use shipmaster_platform::DataRule::{MacOs, Xdg};
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn a_bare_queue_is_the_installation_file_or_installation_queue_missing() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("161-run-queue-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let root = Scratch(root.canonicalize().unwrap());
    let next = "give the queue file's path with --queue=<file>, or run the item without --queue";
    for rule in [MacOs, Xdg] {
        let data = root.0.join(format!("{rule:?} data\n"));
        let file = data.join("queue/queue.toml");
        for spelling in [
            format!("{}", data.display()),
            format!("{}//./", data.display()),
        ] {
            let vars = HomeVars {
                shipmaster_home: Some(spelling.into()),
                ..HomeVars::default()
            };
            let r = run_queue(rule, &vars).unwrap_err();
            assert_eq!(r.code(), INSTALLATION_QUEUE_MISSING);
            assert_eq!(r.code(), "installation_queue_missing");
            assert_eq!(r.by(), "shipmaster");
            let shown = file.display().to_string().replace('\n', "");
            assert_eq!(r.args(), &[("path", shown.clone())]);
            assert_eq!(
                r.text(),
                format!(
                    "shipmaster refused: shipmaster run --queue finds no installation queue\nWhy: --queue with no value names the installation queue, {shown}, and it does not exist\nNext: {next}"
                )
            );
            assert!(!data.exists());
        }
        let r = run_queue(rule, &HomeVars::default()).unwrap_err();
        assert_eq!(r.code(), "installation_queue_missing");
        assert_eq!(r.by(), "shipmaster");
        assert!(r.args().is_empty());
        assert_eq!(
            r.text(),
            format!(
                "shipmaster refused: shipmaster run --queue finds no installation queue\nWhy: --queue with no value names the installation queue, and shipmaster has no data folder: SHIPMASTER_HOME is not set and HOME is not the path of a folder\nNext: {next}"
            )
        );
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "[queue]\nnow = []\n").unwrap();
        let vars = HomeVars {
            shipmaster_home: Some(data.clone().into()),
            ..HomeVars::default()
        };
        assert_eq!(run_queue(rule, &vars), Ok(file.clone()));
        let relative = HomeVars {
            shipmaster_home: Some("relative".into()),
            ..HomeVars::default()
        };
        let invalid = run_queue(rule, &relative).unwrap_err();
        assert_eq!(
            invalid,
            shipmaster_app::find::data_folder(rule, &relative).unwrap_err()
        );
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let invalid = run_queue(rule, &vars).unwrap_err();
        assert_eq!(invalid.code(), "installation_home_invalid");
        assert_eq!(
            invalid,
            shipmaster_app::find::installation_file(&data).unwrap_err()
        );
    }
}
