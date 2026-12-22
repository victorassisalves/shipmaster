//! Item 154: queue checks in memory preserve the reader's contract.
use shipmaster_adapter_item_files::{QueueFile, is_project_name};
use shipmaster_core::QueueSource;
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("item154-{}-{stamp}", std::process::id()));
        fs::create_dir_all(root.join("orq")).unwrap();
        fs::create_dir(root.join("queues")).unwrap();
        Self(root.canonicalize().unwrap())
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn a_text_is_checked_as_the_reader_reads_its_file() {
    let folder = Folder::new();
    let file = folder.0.join("queues/q.toml");
    let reader = QueueFile::new();
    for (tail, valid) in [
        ("# keep this comment\n[queue]\nnow = [\"orq 1\"]\n", true),
        ("[queue]\nnow = [\"orq 1\", \"orq 1\"]\n", false),
        ("[queue]\nnow = [\"other 1\"]\n", false),
        ("[queue]\nnow = [", false),
    ] {
        let text = format!("[projects.orq]\npath = \"../orq\"\n{tail}");
        fs::write(&file, &text).unwrap();
        let read = reader.read(&file);
        assert_eq!(read.is_ok(), valid, "fixture: {text:?}");
        assert_eq!(reader.check_text(&file, &text), read, "input: {text:?}");
    }
    // Exactly 1 MiB remains accepted; the first byte over it changes the refusal.
    let mut text = "[projects.orq]\npath = \"../orq\"\n#".to_owned();
    text.push_str(&" ".repeat((1 << 20) - text.len()));
    fs::write(&file, &text).unwrap();
    assert!(reader.read(&file).is_ok());
    assert_eq!(reader.check_text(&file, &text), reader.read(&file));
    text.push(' ');
    let refused = reader.check_text(&file, &text).unwrap_err();
    assert_eq!(refused.refusal().code(), "queue_file_unreadable");
    assert_eq!(
        refused.refusal().why(),
        format!("{} would be larger than 1 MiB", file.display())
    );
}

#[test]
fn a_project_name_follows_the_readers_rule() {
    for name in ["p1", "orq", "a-b", "9", &"a".repeat(40)] {
        assert!(is_project_name(name), "{name:?}");
    }
    for name in ["", "P1", "p_1", "-p", "p 1", "p.1", &"a".repeat(41)] {
        assert!(!is_project_name(name), "{name:?}");
    }
}
