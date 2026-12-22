//! Item 152: exact bytes, not a reserialization of the queue document.
#![cfg(unix)]
use shipmaster_adapter_item_files::{
    MoveError, QueueMove, ReplaceError, move_to_now, replace_file,
};
use shipmaster_core::QueueList;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

fn moved(before: &str, after: &str, from: Option<QueueList>, position: usize) {
    assert_eq!(
        move_to_now(before, "p", "3"),
        Ok(QueueMove {
            text: after.into(),
            from,
            position
        }),
        "input: {before:?}"
    );
}

#[test]
fn an_entry_alone_on_its_line_moves_with_its_comment() {
    for (before, after, position) in [
        (
            "# before\n[queue] # header\nnow = [ # now\n  \"p 1\", # one\n] # end now\nnext = [ # next\n  \"p 3\", # three\n  \"p 4\", # four\n] # end next\nlater = []\n# after\n",
            "# before\n[queue] # header\nnow = [ # now\n  \"p 1\", # one\n  \"p 3\", # three\n] # end now\nnext = [ # next\n  \"p 4\", # four\n] # end next\nlater = []\n# after\n",
            2,
        ),
        (
            "[queue]\nnow = [\n  \"p 1\" # one\n]\nnext = [\n  \"p 4\",\n  \"p 3\" # three\n]\n",
            "[queue]\nnow = [\n  \"p 1\", # one\n  \"p 3\", # three\n]\nnext = [\n  \"p 4\",\n]\n",
            2,
        ),
        (
            "[queue]\n# before now\nnow = [\n # inside now\n  \"p 1\"\n # after last\n]\n# before next\nnext = [\n # inside next\n    \"p 3\", # mine\n # after moved\n]\n# tail\n",
            "[queue]\n# before now\nnow = [\n # inside now\n  \"p 1\",\n # after last\n    \"p 3\", # mine\n]\n# before next\nnext = [\n # inside next\n # after moved\n]\n# tail\n",
            2,
        ),
        (
            "[queue]\nnow = [\n]\nnext = [\n  \"p 3\"\n]\n[limits]\nwip = 2\n",
            "[queue]\nnow = [\n  \"p 3\",\n]\nnext = [\n]\n[limits]\nwip = 2\n",
            1,
        ),
    ] {
        moved(before, after, Some(QueueList::Next), position);
    }
}

#[test]
fn inline_arrays_and_trailing_commas_keep_their_form() {
    for (before, after, from, position) in [
        (
            "[queue]\nnow = []\nnext = [\"p 3\", \"p 4\"]\n",
            "[queue]\nnow = [\"p 3\"]\nnext = [\"p 4\"]\n",
            QueueList::Next,
            1,
        ),
        (
            "[queue]\nnow = [ ]\nnext = [\"p 2\", \"p 3\", \"p 4\"]\n",
            "[queue]\nnow = [ \"p 3\"]\nnext = [\"p 2\", \"p 4\"]\n",
            QueueList::Next,
            1,
        ),
        (
            "[queue]\nnow = [\"p 1\",]\nnext = [\"p 2\", \"p 3\"]\n",
            "[queue]\nnow = [\"p 1\", \"p 3\",]\nnext = [\"p 2\"]\n",
            QueueList::Next,
            2,
        ),
        (
            "[queue]\nnow = [\"p 1\",]\nnext = [\n  \"p 3\", # mine\n]\n",
            "[queue]\nnow = [\"p 1\", \"p 3\", # mine\n]\nnext = [\n]\n",
            QueueList::Next,
            2,
        ),
        (
            "[queue]\nnow = [\"p 1\"]\nnext = [\n  \"p 3\", # mine\n]\n",
            "[queue]\nnow = [\"p 1\", \"p 3\", # mine\n]\nnext = [\n]\n",
            QueueList::Next,
            2,
        ),
        (
            "[queue]\nnow = []\nnext = [\n  \"p 3\", # mine\n]\n",
            "[queue]\nnow = [ \"p 3\", # mine\n]\nnext = [\n]\n",
            QueueList::Next,
            1,
        ),
        (
            "[queue]\nnow = [\n    \"p 1\"\n]\nnext = [\"p 3\"]\n",
            "[queue]\nnow = [\n    \"p 1\",\n    \"p 3\",\n]\nnext = []\n",
            QueueList::Next,
            2,
        ),
        (
            "[queue]\nnow = []\nnext = [\n  \"p 2\",\n  \"p 3\"]\n",
            "[queue]\nnow = [\"p 3\"]\nnext = [\n  \"p 2\",\n  ]\n",
            QueueList::Next,
            1,
        ),
        (
            "[queue]\nnow = []\nnext = []\nlater = [\"p 3\",]\n",
            "[queue]\nnow = [\"p 3\"]\nnext = []\nlater = []\n",
            QueueList::Later,
            1,
        ),
    ] {
        moved(before, after, Some(from), position);
    }
}

#[test]
fn crlf_a_byte_order_mark_and_a_missing_last_line_end_stay() {
    for (before, after) in [
        (
            "[queue]\nnow = []\nnext = [\"p 3\"]",
            "[queue]\nnow = [\"p 3\"]\nnext = []",
        ),
        (
            "[queue]\nnow = [\n]\nnext = [\n  \"p 3\", # mine\n]",
            "[queue]\nnow = [\n  \"p 3\", # mine\n]\nnext = [\n]",
        ),
    ] {
        for bom in ["", "\u{feff}"] {
            moved(
                &format!("{bom}{}", before.replace('\n', "\r\n")),
                &format!("{bom}{}", after.replace('\n', "\r\n")),
                Some(QueueList::Next),
                1,
            );
        }
    }
}

#[test]
fn the_entry_is_found_by_its_words_in_any_string_form() {
    for entry in [
        "\"p  3\"",
        "\"p\\t3\"",
        "'p 3'",
        "\"\"\"p 3\"\"\"",
        "'''p 3'''",
        "\"\\u0070 3\"",
    ] {
        moved(
            &format!("queue.now = []\nqueue.next = [\"q 3\", {entry}, \"p 33\"]\n"),
            &format!("queue.now = [{entry}]\nqueue.next = [\"q 3\", \"p 33\"]\n"),
            Some(QueueList::Next),
            1,
        );
        moved(
            &format!("queue = {{ now = [], next = [\"q 3\", {entry}, \"p 33\"] }}"),
            &format!("queue = {{ now = [{entry}], next = [\"q 3\", \"p 33\"] }}"),
            Some(QueueList::Next),
            1,
        );
    }
}

#[test]
fn an_entry_in_now_or_in_no_list_and_a_file_with_no_now() {
    let text = "# unchanged\n[queue]\nnow = [\"q 3\", 'p  3', \"p 4\"]\nnext = []";
    moved(text, text, Some(QueueList::Now), 2);
    for (before, after, position) in [
        ("[queue]\nnow = []", "[queue]\nnow = [\"p 3\"]", 1),
        (
            "[queue]\nnow = [\"p 1\",]",
            "[queue]\nnow = [\"p 1\", \"p 3\",]",
            2,
        ),
        (
            "[queue]\nnow = [\n  \"p 1\"\n]\n",
            "[queue]\nnow = [\n  \"p 1\",\n  \"p 3\",\n]\n",
            2,
        ),
    ] {
        moved(before, after, None, position);
    }
    for text in [
        "[queue]\nnext = [\"p 3\"]",
        "# no queue\n[limits]\nwip = 2",
        "queue.next = [\"p 3\"]",
    ] {
        assert_eq!(move_to_now(text, "p", "3"), Err(MoveError::NoNow));
    }
    for text in ["[queue", "[queue]\nnow = ["] {
        assert!(
            matches!(move_to_now(text, "p", "3"), Err(MoveError::Unchecked(why)) if why.starts_with("not TOML: "))
        );
    }
    for key in ["now", "next", "later"] {
        let text = if key == "now" {
            "[queue]\nnow = 1\n".into()
        } else {
            format!("[queue]\nnow = []\n{key} = 1\n")
        };
        assert_eq!(
            move_to_now(&text, "p", "3"),
            Err(MoveError::Unchecked(format!("queue.{key} is not an array")))
        );
    }
}

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("item152-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn replace_file_renames_once_keeps_the_mode_and_writes_through_a_link() {
    let folder = Folder::new("replace");
    let file = folder.0.join("q.toml");
    let link = folder.0.join("link.toml");
    fs::write(&file, b"old").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&file, &link).unwrap();
    let inode = fs::metadata(&file).unwrap().ino();
    let mut calls = 0;
    let result = replace_file(&link.canonicalize().unwrap(), b"old", b"new", &mut || {
        calls += 1;
        assert_eq!(fs::read(&file).unwrap(), b"old");
    });
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(calls, 1);
    assert_eq!(fs::read(&link).unwrap(), b"new");
    let meta = fs::metadata(&file).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o640);
    assert_ne!(meta.ino(), inode);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&link).unwrap(), file);
    assert_eq!(folder.names(), ["link.toml", "q.toml"]);
}

#[test]
fn replace_file_writes_nothing_when_the_file_changed_before_the_rename() {
    let folder = Folder::new("changed");
    let file = folder.0.join("q.toml");
    fs::write(&file, b"old").unwrap();
    let mut calls = 0;
    let result = replace_file(&file, b"old", b"new", &mut || {
        calls += 1;
        fs::write(&file, b"editor save").unwrap();
    });
    assert!(matches!(result, Err(ReplaceError::Changed)), "{result:?}");
    assert_eq!(calls, 1);
    assert_eq!(fs::read(&file).unwrap(), b"editor save");
    assert_eq!(folder.names(), ["q.toml"]);
    let result = replace_file(&file, b"editor save", b"new", &mut || {
        fs::write(&file, b"editor save").unwrap();
    });
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert_eq!(folder.names(), ["q.toml"]);
}
