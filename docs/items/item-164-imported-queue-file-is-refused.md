# Item 164: An imported queue file is refused

Lane: behavior
Area: app, core, journal, queue, refusal, run, status
Branch: item/164-imported-queue-file-is-refused

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- Shipmaster reads the marks that `shipmaster queue import` (item 165) will leave beside the old queue file `<file>` (ADR-018 decision 5): the marker `<file>.orq/imported`, the tombstone `<file>.orq` (a regular file), and the marker inside the folder moved aside, `<file>.orq.imported/imported`. This item fixes their form; nothing writes them yet.
- Every command given such a file refuses it with a new code, `queue_file_imported`, reads included: `status`, `pending`, `wait`, `watch`, `answer`, `close`, `queue`, `start`, `run --queue=<file>`, and `item ready` when the list leads to it. A command that writes looks again after it took its own lock.
- A project's queue lock (item 163) whose kept text names a file with a tombstone has no children to wait for, so the installation queue can take the project.
- No usage line, document version or golden file changes. The error document gains the code `queue_file_imported` and the argument `imported_to`.

Order: ADR-018's item C (decision 11, row 7), first half. It comes after item F (item 163), on main since 708552d. The ADR splits C into C1, this refusal, and C2, the import, when C's measure passes 735 lines. The split is made up front: the ADR estimated C at 550 to 700 lines, and item F, estimated at 300 to 400, measured 498 at its gate and 681 in its PR. C1 lands first, so no release has an import without the refusal.

Status: draft by Claude, 2026-12-25. The pre-RED gate ran the same day in a scratch clone of main at 708552d: this item's RED commit, 9e27494, then its GREEN commit, 0dc4b19, with every case as below. A first pair (b14b711, e1b0ba1) had a real defect that two separate checks found: when the whole move happened between the two looks, `answer` and `item ready` refused with a text that had nothing to do with the import. Choice 7 now says what they do and case 14 checks it. The adversarial check tried 12 wrong versions of the code: 1 failed older locked cases and 11 passed every case; each got a row (cases 5, 6, 7, 9, 10, 12 and 14) that it then fails. Those rows were tried on the first pair, and the final pair passes them. "Run" below means that gate, on macOS only. "Read" means read in the code, not run.

- choice 1: the marks. Each is a regular file with one line, `{"v":1,"imported_to":"<absolute path of the installation's queue.toml>","at":"<time>"}` and a newline, at most 4096 bytes; `at` is a time as the journal writes it, and other keys are allowed. `<file>` is the canonical path the reader gives, so a mark is looked for beside the file a link leads to. "At a place" below is read without following a link at that place.
- choice 2: a file is imported when one of these holds, looked for in this order: (a) `<file>.orq` is a regular file with the line of choice 1 (the tombstone); (b) anything is at `<file>.orq/imported`; (c) anything is at `<file>.orq.imported/imported`. (c) covers the moment between the move of the folder and the tombstone, also when another command made a new `<file>.orq` meanwhile. A mark of (b) or (c) counts whatever it holds, a torn line, a link or a folder included, since the marker is written before the rest: the refusal then has no `imported_to`. A link there is not followed.
- choice 3: a regular file at `<file>.orq` that is not such a line (another version, a relative path, no valid `at`, more than one line, over 4096 bytes), or a link, is not a tombstone: every command does what it does today. A place that cannot be read (a permission, for example) is no mark either, and today's refusals hold.
- choice 4: the import is finished when (a) holds and a regular file, not a link, is at its `imported_to`. In every other state it is not: it is running, or a crash stopped it. Item 165 must move an empty installation queue aside before it writes the tombstone, so (a) never calls an unfinished import finished.
- choice 5: the refusal, exit 1, code `queue_file_imported`, arguments `file` and, when known, `imported_to`, in that order. Control characters are dropped from every path; `<quoted file>` is quoted as the other `Next:` lines quote a path. Finished:
  - `shipmaster refused: queue file <file> was imported into the installation queue`
  - `Why: its entries and its state moved to <to>, and <file> stays as it was, so a read of it would show a stopped copy and a write to it would be lost`
  - `Next: run the command again without the file, which uses the installation queue; for shipmaster run, give --queue with no value`

  Not finished:
  - `shipmaster refused: queue file <file> is being imported into the installation queue`
  - `Why: shipmaster queue import began on it and has not ended, so nothing may read or write its state meanwhile`
  - `Next: wait for that import to end; if none runs, finish it with shipmaster queue import <quoted file>`
- choice 6: where the first look is: right after the queue file's own checks passed (a file that is missing or not valid keeps today's refusal), and before anything in `<file>.orq` is read or made. The refusal inside an agent session, and a usage line, come before it as today. `wait` and `watch --follow` look at each read: an import that starts under `watch --follow` ends it at its next read, and under `wait` after the 12 failed reads in a row that item 144 allows (about a minute).
- choice 7: the look after the command's own lock, before its first write:
  - `queue`: after `queue.lock` is taken, before the queue takes any project lock or starts a child. The lock is let go and its text is as it was. A `queue.lock` that cannot be opened because the mark appeared meanwhile gives this refusal too, not the I/O one;
  - `answer`: after the lock of `answers.jsonl`; nothing is appended. An `answers.jsonl` that cannot be opened or is locked gives this refusal when the file is imported;
  - `item ready`: after `queue-edit.lock`; the queue file keeps its bytes;
  - in `answer` (with a note or not) and `item ready`, a check of the command that refuses between the two looks because the import moved the folder (the wait is not listed, the item lock cannot be read) gives this refusal when the file is imported;
  - `run --queue`: after its item lock and before its first slot, session or branch; the item lock is let go. A folder or item lock that cannot be taken gives this refusal when the file is imported;
  - `close`, which takes no lock of the queue: just before it appends its first row; the journal keeps its bytes.
- choice 8: the list of item 142 is read as today: an imported file is still a listed file that can fit, so `status` or `item ready` with no file and no installation queue ends with this refusal, whose `Next:` line says how to finish the import. With an installation queue the list is not read. The refusal keeps its own code, also in `item ready`.
- choice 9: the project's queue lock. A take or `status`'s read that finds a free lock whose text names a file with a tombstone (choice 2 (a), finished or not) finds no children: the project is free. An import finds every item lock free before it writes the tombstone (ADR-018 decision 5, steps 2 and 3). Today that listing fails, and by item 163's choice 7 the installation queue would start nothing, for good (fact 1). With a marker only, or a regular file that is no tombstone, item 163's rule holds as it is.
- choice 10: for item 165: the undo of an import must also delete the marker in the folder it moves back, or (b) still refuses the file. ADR-018 decision 5 does not say so.

Sources: ADR-018 (decisions 4, 5, 6 and 11, open question (g)); items 030 (`queue.lock`), 069 (answers), 106 (`item ready`), 142 (the list), 152 (`queue-edit.lock`), 153 and 161 (the installation queue) and 163 (the project's queue lock); `docs/specs/spec-04-cli.md` and `spec-05-queue-and-limits.md`.

## Frozen interface

- `shipmaster_core`: `refusal_code::QUEUE_FILE_IMPORTED` = `"queue_file_imported"`; `RefusalCode::QueueFileImported`, last in `ALL`; `refusal_arg::IMPORTED_TO` = `"imported_to"`; `ImportedQueue::new(to: Option<&Path>, finished: bool)` with `to() -> Option<&Path>` and `finished() -> bool`; with no `to` the refusal is the unfinished one (`Debug`, `Clone`, `PartialEq`, `Eq`); `queue_file_imported_refusal(file: &Path, imported: &ImportedQueue) -> Refusal`.
- `shipmaster_adapter_journal`: `imported_queue(file: &Path) -> Option<ImportedQueue>`, the one place that decides; the GREEN may add a helper over it; `QueueLockFile::take` and `AnswerFiles::append` give `ToolError::Refused` with that refusal when their folder's file is imported. Their signatures do not change.
- The commands' arguments, exits and other texts do not change.

The texts, the code and the arguments of choice 5 and the marks of choice 1 are frozen too.

## Discovery card

- Problem:
  - After `shipmaster queue import` the old queue file still reads as a queue: a `status` of it would show a stopped copy as live, and an `answer`, a `start` or a run given it would write state that the installation queue never sees.
  - With a tombstone in place, the project's queue lock still names the old file, and the listing of its item locks fails, so the installation queue would never start anything (fact 1).
- Success signal:
  - With the marks of an import beside a queue file, every command given it exits 1 with `queue_file_imported`, names the installation queue in `imported_to`, and writes nothing.
  - An import that begins while `answer`, `close`, `item ready`, `queue` or `run --queue` is between its first look and its write stops that write.
  - With the project's queue lock naming an imported file, the installation queue starts the project's entries.
- Out of this item:
  - `shipmaster queue import` itself, its locks and its copy (item 165); the undo of an import;
  - older binaries, which refuse the tombstone with their own I/O texts (ADR-018 decision 5; item 165 tests them);
  - the usage lines and the `Next:` texts of other refusals (item E).
- Process:
  - RED stubs: the frozen interface, with `queue_file_imported_refusal` giving `Refusal::new("shipmaster", "not built yet", "", "")`, `imported_queue` giving `None`, the code constant, and no `RefusalCode` variant. A stub's unused argument takes a leading `_`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run, at the RED: with a tombstone at `<A>.orq` and the project's queue lock free with a text naming A, `shipmaster status <B>` prints `project p1 <p>: cannot be read: its queue lock cannot be read: item lock failed: cannot list <A>.orq/items: Not a directory (os error 20)`, and `shipmaster queue <B> --once` prints `its queue lock cannot be taken` with the same detail and `nothing fresh starts while it cannot`, starts nothing, and leaves the lock's text naming A. So the project stays blocked (choice 9).
2. Run: the RED commit, the whole workspace: 1,997 tests, 1,981 passed and 16 failed: every case of this item but case 4, a control. No older case failed but case 17's.
3. Run: the GREEN commit, the whole workspace: 1,997 tests, all passed. `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed.
4. Run: an import under `shipmaster wait` ended it 59 s after the marker, by item 144's 12 failed reads (choice 6).
5. Run: against main at 708552d, without tests and docs: 309 product lines added and 105 removed (`git diff --numstat` over `crates/*/src`). About 43 on each side are the opening of `answers.jsonl`, moved into a function of its own.

## Spec

Docs change in the GREEN: `docs/specs/spec-04-cli.md` gains one bullet after the one of item 161 (the marks, the refusal, the second look); `docs/specs/spec-05-queue-and-limits.md` gains one sentence in the bullet of the queue file.

## Acceptance criteria

In `crates/shipmaster-core/tests/queue_file_imported.rs` (new):

1. `the_refusal_of_a_finished_import_names_the_installation_queue`: the three lines, the code and the arguments `file`, `imported_to` in that order; control characters in both paths are dropped.
2. `the_refusal_of_an_unfinished_import_says_how_to_finish_it`: with and without `to`: the three lines, `imported_to` only when known; a file with a space and a quote is quoted in the `Next:` line.
3. `a_queue_lock_that_refuses_ends_the_queue_with_that_refusal`: `queue_loop` over a lock whose `take` gives `ToolError::Refused` returns that refusal unchanged, code and arguments included, starts no child and takes no project lock.

In `crates/shipmaster-adapter-journal/tests/imported_queue.rs` (new; each test makes its own folder with a counter of the process in its name and `fs::create_dir`):

4. `a_file_with_no_mark_is_not_imported`: no `.orq`; a `.orq` folder with state and no marker; a `.orq.imported` folder with no marker; and a regular `.orq` file that is empty, not JSON, of version 2, with a relative path, with two lines, with no newline, with an `at` that is no time, or over 4096 bytes; and a link at `<file>.orq` to a file with a good line. The look creates nothing.
5. `a_marker_counts_whatever_it_holds`: in `<file>.orq`: a good line gives its path and not finished, also when a file is at that path; a torn line, a folder and a dangling link give no path and not finished; a link to a good line gives no path. A `<file>.orq` folder that cannot be read (mode 000), with a marker in it, is no mark.
6. `a_tombstone_is_finished_only_with_the_installation_file_there`: a regular file at `imported_to`: finished; nothing there, a folder or a link: not finished, with the path. One more key, or a line of exactly 4096 bytes with its newline, is still a tombstone.
7. `the_folder_moved_aside_counts_until_the_tombstone_is_there`: `<file>.orq.imported/imported` with no `<file>.orq`, and with a new empty folder `<file>.orq`: not finished, with the path; with a tombstone too, the tombstone decides; with a marker in both folders, the one in `<file>.orq` gives the path.
8. `the_queue_lock_is_not_kept_on_an_imported_file`: `QueueLockFile::take` with a marker, and with a tombstone: `Refused` with the code; with the marker, `queue.lock` is free after it and keeps an older holder's text byte for byte; the same refusal, not `Held`, while another holder has the lock and the marker is there.
9. `an_answer_is_not_appended_to_an_imported_file`: `AnswerFiles::append` with a marker: `Refused` with the code, `answers.jsonl` byte for byte as it was, and its lock free; the same while another holder has that lock; with a tombstone, the same refusal and the tombstone as it was; for a queue file named `b.orq`, the refusal names `b.orq`.
10. `a_project_lock_naming_an_imported_file_has_no_children`: a kept text naming A, whose `.orq` is a tombstone (finished, and not): `other_queue` for B gives nothing and B's take passes and writes B; with a regular file that is no tombstone both are errors as today; with a marker only and an item lock of A held, A still holds the project; with a tombstone and the project's lock held, `other_queue` still gives its holder.

In `crates/shipmaster-cli/tests/imported_queue_file.rs` (new):

11. `every_command_refuses_a_file_whose_import_ended`: `status`, `pending`, `wait`, `watch`, `answer`, `close`, `queue --once`, `start` and `run --queue=<file>`, each with the tombstone and the installation file there: exit 1, empty stdout, the three lines of choice 5; the whole tree is as it was; no fake of an agent, `shipcraft` or `gh` is called. The same for `status` given a link to the file.
12. `every_command_refuses_a_file_whose_import_did_not_end`: the same commands with a marker only: the other three lines, and nothing is written; `close` of a project the file does not name gives this refusal too; a file that is not valid, with a marker, keeps today's refusal.
13. `the_error_document_names_the_installation_queue`: `status`, `pending`, `watch` and `answer` with `--json` on the finished import: `shipmaster-error` with the code and `args` `file` and `imported_to`; with a torn marker, no `imported_to`.
14. `an_import_that_begins_after_the_first_look_stops_the_write`: a `git` first in `PATH` writes the marker at its first call, then runs the real one: `answer` appends nothing, `close` writes no row, `run --queue` leaves its item lock free and starts no session and no branch, and `item ready` leaves the queue file's bytes; each is refused with this code. `answer` and `close` run on an item with a refused attempt, `item ready` on one with none. In a second round the `git` does the whole move at its first call (the folder to `<file>.orq.imported` with its marker, the tombstone in its place): `answer`, `item ready` and `run --queue` give this refusal, and not the one of a folder or lock that cannot be used, and the tombstone keeps its bytes. `watch --follow` on a held item lock ends with this refusal once the marker appears, and so does `wait` with `SHIPMASTER_POLL_MS=250` after its first read. In the first round, `answer ... retry --note` appends nothing either, and `run --queue` whose item lock another holder has gives this refusal.
15. `a_listed_file_that_was_imported_is_refused_and_says_how_to_finish`: no installation queue and a list with the one file, with a marker: `status` and `item ready` with no file give this refusal, `item ready --json` with the code `queue_file_imported`; with an installation queue there, `status` reads that one.
16. `the_installation_queue_takes_a_project_whose_lock_names_the_imported_file`: the project's queue lock is free and its text names the old file, which has a tombstone: `shipmaster status` shows the entry as it can start, and `shipmaster queue --once` starts it.

Changed in place:

17. `crates/shipmaster-core/tests/refusal_kinds.rs`, `every_kind_has_its_frozen_name`: `queue_file_imported` after `project_in_other_queue`, and 37 kinds.

### Locked cases

Near this item, and as they are: `queue*.rs`, `answer*.rs`, `close.rs`, `wait.rs`, `watch*.rs`, `find_queue_file.rs`, `installation_*.rs`, `item_ready.rs`, `run_queue.rs`, `run_item_lock*.rs`, `project_queue_lock.rs` and `json_*.rs` of the CLI; `queue_lock*.rs`, `answers*.rs` and `project_queue_lock.rs` of the journal adapter; the arch tests.

| Boundary | Cases |
|---|---|
| What counts as a mark, and what does not | 4, 5, 6, 7 |
| Every command, reads included | 11, 12, 15 |
| An import between the first look and the write | 3, 8, 9, 14 |
| Crash states: marker only, moved folder only, tombstone with no installation file | 5, 6, 7, 12 |
| The project's queue lock after an import | 10, 16 |
| JSON | 13, 15 |

## Limits and open points for later items (not tested here)

- L1: the looks of `status`, `pending`, `wait` and `watch` are one look before the read; an import that begins during one read may still give one old view.
- L2: `close` holds no lock of the queue, so an import that begins after its second look does not stop its rows. They go to the project's journal, which the import does not move.
- L3: `start` looks once; the queue it starts looks again after its lock, and `start` then names the log.
- L4: the gate ran on macOS only. No case branches on the OS.
- L5: a command whose second look refuses may leave a new empty `queue.lock`, `answers.jsonl`, `queue-edit.lock` or folder `<file>.orq`, made when it opened its lock; item 165 must accept such a folder when it writes the tombstone. After a whole move of the folder, a check of `close` between its two looks can give its own refusal first; it writes nothing either way.
- L6: a path that is not UTF-8 is written in a mark with replacement characters (item 165 writes it).

## Pre-RED gate

- Anchor: 708552d
- Result: passed
- Cases: 17
- Product lines: 309
- Adversarial check: 708552d

## Expected size

17 cases: 16 new and 1 changed in place. The cap is 24. At RED, 16 fail and case 4 passes as a control.

Product lines, measured against main at 708552d: 309 added and 105 removed (fact 5), 420 at the factor 1.36. The item needs no further split. The GREEN stops above 735 measured product lines.

## For the desktop app

> A queue file that was imported is refused by every command with the code `queue_file_imported`; `args.imported_to` is the installation's queue file. The app then calls the commands with no file.
