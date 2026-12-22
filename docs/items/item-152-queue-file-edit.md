# Item 152: The queue file keeps every other byte when one entry moves

Lane: behavior
Area: item-files, journal, queue
Branch: item/152-queue-file-edit

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- The item-files adapter gains the one edit that Shipmaster will make to a queue file: `move_to_now` moves the entry `"<project> <id>"` to the end of `now`, from `next` or `later`, or adds it when it is in no list. It cuts and puts by byte position, so every other byte stays: comments, the form of the lists, CRLF line ends, a byte order mark and a missing last line end. An entry already in `now` stays, with the text as it was.
- The result is checked in memory before it is returned: its lists are the old ones but for the one entry moved, and every byte outside the two lists the move touches is the same.
- `replace_file` writes the new bytes by one rename over the file a link leads to, keeps the old file's mode, and writes nothing when a last read just before the rename finds other bytes.
- The journal adapter gains the lock of these edits, `<file>.orq/queue-edit.lock`: a file of its own beside the queue file, not `queue.lock`, which a running queue holds for its whole life. A second holder waits, then refuses.
- No command calls them yet: no command, document, refusal code or text that a person sees changes. Item 106 (`shipmaster item ready`) is the first caller.

Order: after item 105, which is on main. This item must be on main before item 106's RED, since item 106's GREEN calls it. Item 106 comes next.

Status: draft by Claude, 2026-12-21. Item 106's contract measured its whole change at 918 product lines, over the limit of 735, and split it in two (item 106, choice 16): this item is the first part. The pre-RED gate ran the same day in a scratch clone of main at ae76b50, as stacked commits: this item's RED, then its GREEN, then item 106's RED and GREEN on top, with every case as below. "Run" below means that gate, on macOS only, with real git and fakes of `gh`, `shipcraft` and the agents. "Read" means read in the code, not run. The functions were also driven through item 106's built command on 16 forms of the queue file, with two to five calls at once, and against a running `shipmaster queue` (facts 5 to 7). A review by another session the same day drove 33 more forms and found one that the edit broke: a commented entry put into an inline `now` whose last entry has no `,` after it, such as `now = ["p1 900"]`. The `,` and the entry went to the same place in the wrong order, the check in memory refused the text as not TOML, and nothing was written. The GREEN now makes two edits at one place in the order it makes them (choice 4), case 2 gained that row, and the gate ran again on the corrected commits (fact 9). A second review the same day drove 1,500 random forms of the queue file through item 106's built command and found none that the edit broke (item 106, fact 14); it changed nothing in this item.
- choice 1: open questions (h) and (j) of ADR-013 are answered as recommended. The orchestrating session took them on 2026-12-21, under Victor's standing delegation for the orq items. A later item can change each of them.
  - (h) The lock of item 107 is not an item of its own. It lands with the write, in this item, so no release has the write of the queue file without the lock. The recommended answer put it into item 106; item 106 grew too large for one item, and this item, which comes first, carries the write and the lock together, so the reason of the answer still holds. Item 107's `--rev` and `stale_card` go to item 113. This item's GREEN makes item 107's file say where its work went.
  - (j) The write gets the three additions at the end of ADR-013 section 4. This item builds the first two: CRLF line ends and a byte order mark stay, and the check in memory also compares the bytes outside the edit; the lock has a name of its own, `queue-edit.lock`, in the folder of `QueueSpec::folder()`, given by the caller. The third, an answer that names `shipmaster start` when no queue runs, is item 106's, since this item has no answer.
- choice 2: the edit goes in the item-files adapter, beside the queue reader, and the lock in the journal adapter, beside `queue.lock` and its probe. The app, which item 106 adds the command to, joins them: it takes the lock, reads the file, calls `move_to_now`, runs the queue reader on the result, and calls `replace_file`. The adapters do not call each other.
- choice 3: the entry is found by its two words, as the queue reader splits them (`split_ascii_whitespace`), in any string form: basic, literal, multi-line, with escapes. It moves as it was written. An entry of another project with the same id is another entry and stays. The first entry that matches, in the order `now`, `next`, `later`, is the one moved; the queue reader refuses a file that names an entry twice, so item 106 never gives such a file.
- choice 4: the edit cuts and puts by byte position, from the spans of `toml_edit`'s parser (`ImDocument::parse`), which counts them in the bytes of the text, a byte order mark included.
  - The cut: an entry alone on its line takes the whole line, its comment and line end included, with a `,` added after the value when the line has none. Any other entry takes its value and the `,` and blanks after it on its line; when no `,` follows it there, it takes the value and the `,` before it on the same line, when there is one. So a last entry that shares its line with `]` leaves the `,` of the line before it, and the list keeps a trailing `,`.
  - The put, when `]` of `now` is alone on its line: the entry goes on a new line just before that line. A moved whole line goes as it was cut. Any other entry gets the indent of the last entry of `now` when that entry starts its line, else the indent of `]` and two spaces, then the entry, a `,` and the file's line end. The last entry of `now` gains a `,` right after its value when none follows it, past blanks, line ends and comments.
  - The put, when `]` shares its line: a moved whole line that has a comment goes just before `]` as one space and that line without its indent, so `]` ends up on the next line; the last entry of `now` gains a `,` as above. Any other entry, or the value alone of a whole line with no comment, goes after the last value of `now` as `, <entry>`, or, in an empty `now`, just before `]` (so `[ ]` becomes `[ "p 3"]`).
  - Two edits at one place are made in the order they are made: the `,` of the last entry, then the entry. The line end is the file's: CRLF when the file has one.
- choice 5: an entry in no list is added at the end of `now` as `"<project> <id>"`. An entry in `now` already gives the same text, `from` `Some(Now)` and its place; nothing is checked or cut.
- choice 6: a text with no `now` list gives `MoveError::NoNow`: also no `[queue]` table, and dotted keys with `next` only. Adding a key or a table would be an edit outside the lists, which the check refuses.
- choice 7: the check in memory parses the result again with `toml_edit`: its three lists must be the old ones but for the one entry moved, and every byte outside the spans of the two lists the move touches must be the same as before. A form that the cut does not handle is refused here as `MoveError::Unchecked`, with what failed, and nothing is returned to write (fact 5). The third check of ADR-013 section 4, that the queue reader accepts the result, needs the reader's rules for a text, which item 106 adds (`QueueFile::check_text`); item 106 runs it.
- choice 8: `replace_file` makes `.<name>.shipmaster-<pid>.tmp` in the folder of the file it is given, which the caller gives as the canonical path, so the write goes to the file a link leads to and the link stays. It opens it with `create_new`, writes and syncs it, and gives it the old file's mode. Then it calls `before_rename`, reads the file again, and renames the new file over it only when those bytes are the ones the edit started from; else `ReplaceError::Changed`. A failed step removes the new file. The folder is synced after the rename when it can be opened.
- choice 9: the lock is `<folder>/queue-edit.lock`, made like `queue.lock` (item 030): the folder with mode 0700 when it is missing, a link in place of the folder or of the lock refused, no link followed, an exclusive OS lock, held until the guard is dropped. `hold(wait)` tries every 50 ms and refuses once `wait` has passed. It never takes `queue.lock`. The caller gives the folder (`QueueSpec::folder()`, which ADR-017 plans to rename) and the wait (item 106: 10 s).
- choice 10: the lock's texts name `shipmaster item ready`, the one command that takes it (item 106): a person reads them in item 106's `queue_write_failed` refusal.
- choice 11: the split (item 106, choice 16). This item has 444 measured product lines (604 expected) and 9 cases in two adapter test files; item 106 keeps the command and 14 cases. This item writes no file of a person by itself, so no release has a write of the queue file without the lock. The orchestrating session gave it the id 152, the first free id after the plans.

Sources: ADR-013 (section 4, open questions h and j); item 106's contract (choice 16, the split); items 030 and 143 (`queue.lock` and its probe); item 142 (the queue reader's search); the audit of 2026-12-17 of item 106 (the `toml_edit` run, the comment of the moved entry, CRLF and the byte order mark); `docs/specs/spec-05-queue-and-limits.md`.

## Discovery card

- Problem:
  - Item 106 must write the queue file, and a plain TOML edit breaks what a person wrote: with `toml_edit`'s remove and push, the comment of the moved entry stays behind, CRLF becomes LF and the byte order mark is dropped (fact 1).
  - Two writers at once can each write over the other's change, and an editor's save can come between a read and a write.
- Success signal:
  - `move_to_now` gives the bytes of the file with only the one entry moved, in every form of the cases: multi-line and inline lists, comments on any line, trailing commas, CRLF, a byte order mark, no last line end, dotted keys and an inline table.
  - `replace_file` writes by one rename through a link and keeps the mode, and writes nothing when the bytes changed before the rename; a second holder of the edit lock waits, then refuses with the lock's path.
- Out of this item:
  - any command, document, refusal code or text (item 106);
  - the queue reader's check of the result (`QueueFile::check_text`, item 106);
  - `--rev`, `item unready` and `stale_card` (item 113);
  - adding a `now` list or a `[queue]` table to a file that has none (choice 6);
  - reordering `now` (ADR-013, "Out of this ADR").
- Process:
  - RED stubs: in `crates/shipmaster-adapter-item-files/src/queue_edit.rs` (new), `QueueMove`, `MoveError` and `ReplaceError` as frozen below, and `move_to_now` and `replace_file` that give `Err(MoveError::Unchecked(..))` and `Err(ReplaceError::Failed(..))`; their re-export from the adapter's root. In `crates/shipmaster-adapter-journal/src/queue_lock.rs`, `QueueEditLock` with `new` and a `hold` that gives `Err`, and `QueueEditGuard` holding an `Option<File>` (clippy refuses a `drop` of a value that does not need it, `drop_non_drop`); their re-export. A stub's unused argument takes a leading `_`.
  - The GREEN adds `toml_edit = { version = "0.22", default-features = false, features = ["parse"] }` to the item-files adapter's manifest. `Cargo.lock` gains that one line and no new version: `toml_edit` 0.22.27 is there for `toml`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run, on main's `toml_edit` 0.22.27, a plain remove from `next` and push to `now` (`DocumentMut`, `Array::remove`, `Array::push`), on two files: the comment `# three` of the moved entry stayed in `next`, after the `[`; the comment `# two` of the last `now` entry ended after the new entry; CRLF became LF; the byte order mark was dropped. `ImDocument::parse` gives the span of each array and each value, counted in the bytes of the text with the byte order mark, so a cut by byte position needs no other parser.
2. Run, the whole workspace at this item's RED commit, on main at ae76b50: 1,864 passes and 9 failures, the 9 cases, each on its first assertion against a stub: cases 1 to 5 on `Err(Unchecked("not built yet"))` where `Ok(QueueMove { .. })` is expected, cases 6 and 7 on `Failed("not built yet")`, case 8 on the `Err` of `hold` where the lock is expected, and case 9 on `not built yet` where `cannot take ` is expected. `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed.
3. Run, against main at ae76b50, the RED and the GREEN together add 444 product lines and remove 1 (`git diff --numstat` over `crates/*/src`): `queue_edit.rs` 370, `queue_lock.rs` 71, the item-files adapter's `lib.rs` 2 and the journal adapter's 1 (one changed line). The RED's stubs are 75 of them.
4. Run, at the GREEN commit, the whole workspace: 1,873 passes, item 105's 1,864 and the 9 new cases. The test files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed. The scratch `HOME` of the test runs was not written.
5. Run, through item 106's built command on top of this item: 16 forms of the queue file, multi-line lists with comments (the entry's comment went with it), inline lists, trailing commas, CRLF with a byte order mark, the entry first, last and the only one, an empty multi-line `now`, no line end at the end of the file, dotted keys (`queue.now = []`), an inline table (`queue = { ... }`, the words split by a tab), an entry in no list (added), one in `now` (nothing changed): the bytes differed only as choice 4 says. No `now` list and no `[queue]` table: `NoNow`. An entry whose `,` stands at the start of the next line (`"p1 901" # mine` then `, "p1 902"`): the cut left a line that starts with `,`, the check in memory refused it with ``not TOML: invalid array expected `]` ``, and nothing was written (L1). The same for the first entry of a list written with each `,` at the start of a line.
6. Run, through item 106's built command: five calls at once on one file, for five entries of a multi-line `next`, 20 times: every time all five were in `now` and `next` was empty. A file reached through a link: the target written, the link kept. A file with mode 0600: 0600 after. Beside the file: `q.toml.orq/queue-edit.lock` only.
7. Run, through item 106's built command, against a running `shipmaster queue <file>`: `queue.lock` was still held by the queue after an edit, and the queue read the change at its next plan. The edit lock and the queue lock do not hold each other.
8. Read: `QueueSpec::folder()` is `<canonical file>.orq`; `shipmaster queue` holds `queue.lock` there for its whole life (item 030), and `QueueLockFile::probe` tells a held lock from a reader's (item 143). `hold` checks the folder with `shipmaster_platform::links::real_root`, which gives `<folder> is a symlink` for a link in place of the folder.
9. Run, by the review, on the corrected commits: the RED, the GREEN and item 106's two commits on top, each with the whole workspace, `cargo fmt --check` and clippy, with the counts of facts 2 and 4; and item 106's built command on 33 more forms of the queue file (comments with `]`, `,` and quotes, `next` before `now`, tabs, multi-line and literal strings, escapes, two entries on one line, mixed line ends, a file of exactly 1 MiB, and the three forms of a commented entry into an inline `now`), with ten calls at once (five for one entry), 20 times: each changed the bytes only as choice 4 says, or was refused with nothing written.

## Behavior

### The edit

`move_to_now(text, project, item)`:
- `text` is the queue file's text, a byte order mark included; `project` and `item` the entry's two words.
- An entry in `now`: `Ok` with the same text, `from` `Some(Now)` and its place from 1.
- An entry in `next` or `later`: cut and put at the end of `now` (choice 4), `from` that list. An entry in no list: `"<project> <item>"` added at the end of `now`, `from` `None`. `position` is the number of entries `now` had, plus 1.
- `Err(NoNow)` when the text has no `now` list (choice 6); `Err(Unchecked(why))` when the text is not TOML, a list is not an array, or the result fails the check in memory (choice 7).

### The write

`replace_file(file, read, new, before_rename)`:
- `file` is the canonical path; `read` the bytes the edit started from; `new` the bytes to write.
- `Ok(())` after one rename; the old file's mode kept, the link that led to it kept.
- `Err(Changed)` when the bytes read again right after `before_rename` are not `read`: nothing written, no new file left.
- `Err(Failed(why))` for a failed step, the file as it was and no new file left.

### The lock

`QueueEditLock::new(folder).hold(wait)`:
- Makes `folder` with mode 0700 when it is missing, then opens and locks `folder/queue-edit.lock`. The guard holds the lock until it is dropped.
- Another holder: tries every 50 ms, then refuses once `wait` has passed.
- A link in place of the folder or of the lock: refused, and nothing is written where it leads.

### Docs (the GREEN's edits)

No spec sentence becomes false: no command writes the queue file yet, so specs 04, 05 and 06 and the README keep "never writes" until item 106.
- `docs/adr/adr-013.md`: "Implementation at main" names item 152 as built (the edit of the queue file, its write and its lock, which no command calls yet), item 106 as not built yet, items 112 to 114 as files with a title only, and item 107 as ended (open question h); open question (h) ends with "Answered as recommended on 2026-12-21 by the orchestrating session, under Victor's standing delegation for the orq items, with one change: the lock lands with the write in item 152, which comes before item 106 since item 106 grew too large for one item, so still no release has the write without the lock (item 152); a later item can change it."; open question (j) ends with "Answered as recommended on 2026-12-21 by the orchestrating session, under Victor's standing delegation for the orq items: item 152 builds the first two, and item 106 the third, with the answer; a later item can change it."; "Order" gains 152 before 106: "102, 103, 104, 105, 152 (the edit of the queue file and its lock, split from 106), 106, 113, ...".
- `docs/items/item-107-queue-edit-lock.md`: its title and `Lane:` stay; its status says that it ended as an item on 2026-12-21 (open question h), that its lock went into item 152, with the write of the queue file and before item 106, the first command that writes the file, so no release has the write without the lock, that its `--rev` and `stale_card` go to item 113, and that nothing is left to build there.

## Frozen interface

No command line, text, exit, document or code changes. The Rust names that the tests call are frozen:

```rust
// shipmaster_adapter_item_files (new file queue_edit.rs, re-exported from the root)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueMove {
    pub text: String,              // the new text; the old one when the entry was in `now`
    pub from: Option<QueueList>,   // where the entry was; None when it was in no list
    pub position: usize,           // its place in `now` afterwards, from 1
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError { NoNow, Unchecked(String) }
#[derive(Debug)]
pub enum ReplaceError { Changed, Failed(String) }
pub fn move_to_now(text: &str, project: &str, item: &str) -> Result<QueueMove, MoveError>;
pub fn replace_file(
    file: &Path,
    read: &[u8],
    new: &[u8],
    before_rename: &mut dyn FnMut(),
) -> Result<(), ReplaceError>;

// shipmaster_adapter_journal (queue_lock.rs, re-exported from the root)
pub struct QueueEditLock { /* private */ }
pub struct QueueEditGuard { /* private; the lock is held until it is dropped */ }
impl QueueEditLock {
    pub fn new(folder: &Path) -> QueueEditLock;
    pub fn hold(&self, wait: std::time::Duration) -> Result<QueueEditGuard, ToolError>;
}
```

`QueueList` is `shipmaster_core::QueueList`; `ToolError` is `shipmaster_core::ToolError`.

The errors of `hold` are `ToolError::Failed` with `what` `queue lock` and one of these `detail`s, `<lock>` being `<folder>/queue-edit.lock` and `<s>` the wait in whole seconds:

```text
another shipmaster item ready held <lock> for <s> s
cannot take <lock>: <the operating system's words, or "not a regular file">
cannot create <folder>: <the operating system's words>
<folder> is a symlink
<folder> is not a folder
```

The tests check the first exactly, and the second by its prefix `cannot take ` for a link in place of the lock. `Unchecked`'s text starts with `not TOML: ` for a text that does not parse, is `queue.<key> is not an array` for a list that is not an array, and is `its lists are not the old ones with the one entry moved` or `a byte outside the lists it moves the entry between changed` for a result that fails the check; `Failed`'s text is `creating <tmp> failed: `, `writing <tmp> failed: `, `renaming <tmp> failed: `, `reading the mode failed: ` or `reading it again failed: `, followed by the operating system's words. The tests do not check those texts.

Facts that keep the RED right:
- Names that exist only once the RED's stubs are there: all the names above. The stubs hold the frozen types and signatures; only the bodies of `move_to_now`, `replace_file` and `hold` are the GREEN's.
- Each case fails on its first assertion against a stub (fact 2), not on a missing name.
- The test folders are made under `CARGO_TARGET_TMPDIR`, named `item152-<name>-<pid>`, and removed at the end of each case.
- Both test files use `std::os::unix`; `queue_edit_lock.rs` is `#![cfg(unix)]`. The Windows job of CI checks the workspace without its tests.

Unchanged: every command, line, exit code, key and document; the queue reader and its rules; `QueueLockFile`, `queue.lock` and its probe; the item locks.

## Acceptance criteria (countable)

The cases are 1 to 9, in the order of the files. All are new.

In `crates/shipmaster-adapter-item-files/tests/queue_edit.rs` (new):

1. `an_entry_alone_on_its_line_moves_with_its_comment`: four multi-line files: the moved entry's comment goes with it, the others stay; a last entry with no `,` gains one, and so does the last of `now`; comments before, after and inside both lists and on their headers; the only entry of `next` into an empty multi-line `now`, with a table after. Fails at RED.
2. `inline_arrays_and_trailing_commas_keep_their_form`: first, middle and last of an inline `next`; `now` as `[]`, `[ ]` and with a trailing comma; a commented entry into an inline `now`, with and without a `,` after its last entry; an inline entry into a multi-line `now`, with the indent of its last entry; a last entry that shares its line with `]`; from `later`. Fails at RED.
3. `crlf_a_byte_order_mark_and_a_missing_last_line_end_stay`: four files, inline and multi-line, with a byte order mark, CRLF and no line end at the end. Fails at RED.
4. `the_entry_is_found_by_its_words_in_any_string_form`: two spaces, a tab escape, a literal and a multi-line string, dotted keys, an inline table; `"q 3"` and `"p 33"` stay. Fails at RED.
5. `an_entry_in_now_or_in_no_list_and_a_file_with_no_now`: in `now` (the same text, its place); in no list, into three forms of `now`; `NoNow` for no `now`, no `[queue]` and dotted keys with `next` only. Fails at RED.
6. `replace_file_renames_once_keeps_the_mode_and_writes_through_a_link`: through a link's target: the new bytes, mode 0640 kept, a new inode, `before_rename` called once, the link kept, no file left beside. Fails at RED.
7. `replace_file_writes_nothing_when_the_file_changed_before_the_rename`: a save in `before_rename`: `Changed`, the save kept, no file left beside; the same bytes read again: replaced. Fails at RED.

In `crates/shipmaster-adapter-journal/tests/queue_edit_lock.rs` (new):

8. `the_edit_lock_is_its_own_file_and_waits_for_another_holder`: the folder made with mode 0700 and the lock file; a second holder waits 1 s and gives the exact detail; a waiting holder gets the lock once the first lets go; a held `queue.lock` does not hold it. Fails at RED.
9. `a_link_in_place_of_the_lock_or_its_folder_is_refused`: both refused, and nothing written where the links lead. Fails at RED.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 2 and 4). No older test file changes. Near this item, and as they are: `queue_file*.rs`, `queue_paths.rs` and `queue_refusal_codes.rs` of the item-files adapter; `queue_lock.rs`, `queue_lock_probe.rs`, `item_lock_files.rs` and `item_lock_list.rs` of the journal adapter; the arch tests.

| Boundary | Cases |
|---|---|
| A whole line with its comment, the commas of both lists | 1 |
| Inline lists, trailing commas, from `later` | 2 |
| CRLF, a byte order mark, no last line end | 3 |
| The words in any string form, another project's entry | 4 |
| Already in `now`, in no list, no `now` | 5 |
| One rename, the mode, a link | 6 |
| A save before the rename | 7 |
| The lock's file, its wait, `queue.lock` apart | 8 |
| A link in place of the lock or its folder | 9 |

## Limits and open points for later items (not tested here)

- L1: a form that the cut does not handle, such as a `,` at the start of the line after the entry, is refused by the check in memory (fact 5). The person moves such an entry by hand.
- L2: a moved line keeps its own indent; an entry with a comment that goes into an inline `now` makes `now` end on a new line (choice 4, case 2).
- L3: one window stays: an editor that saves between the last read and the rename loses its save. Item 106 says so in spec 05 and spec 04.
- L4: a crash between the create and the rename leaves `.<name>.shipmaster-<pid>.tmp` beside the queue file; no later call removes it. A call whose process id matches such a file fails on `create_new` until it is removed.
- L5: only the mode is kept: owner, group, extended attributes and ACLs of the old file are not copied, and the system may drop a set-group-id or sticky bit. The new file is made with the default mode, then given the old one before the rename. A file with no write permission is replaced too, since a rename needs only the folder's; a second hard link to the file keeps the old bytes. The folder's sync after the rename is best effort.
- L6: the lock waits by polling every 50 ms, so a waiting call gets it up to 50 ms after it is let go; calls are not served in order.
- L7: the queue reader refuses every queue file on Windows (item 142, fact 9), so these functions have no caller there; their tests run on Unix only.

## Pre-RED gate

- Anchor: ae76b50
- Result: passed
- Cases: 9
- Product lines: 444

## Expected size

9 cases, all new. The cap is 24. At RED, all 9 fail.

Product lines, measured against main at ae76b50, without tests and docs: 444 added and 1 removed (fact 3), 604 at the factor 1.36. The item-files adapter has 372 (`queue_edit.rs` 370, `lib.rs` 2), the journal adapter 72 (`queue_lock.rs` 71, `lib.rs` 1). The RED's stubs are 75 of them. Tests: 353 lines in two new files (268 and 85). Docs: 5 changed lines in two files. One line in a manifest and one in `Cargo.lock`.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the lock becomes an item of its own, to land with this one before item 106: this item keeps cases 1 to 7, and the next one cases 8 and 9.

## For the desktop app

> Nothing changes for the app: no command, document, code or text. Item 106 adds `shipmaster item ready`, which uses this edit, its write and its lock.
