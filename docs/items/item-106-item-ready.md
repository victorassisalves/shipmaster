# Item 106: A person moves a ready card into the queue

Lane: behavior
Area: app, card, cli, json, queue, refusal
Branch: item/106-item-ready-2

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- A new command, `shipmaster item ready <project> <id> [--json]`, puts the entry `"<project> <id>"` at the end of `now` in a queue file, once the card can be marked ready. It takes no file. It finds the queue in the order of ADR-018 decision 4 without its first step: the installation queue, `<data>/queue/queue.toml`, when it exists, found as item 153 finds it; else the one listed queue file that names the project of the working folder, the search of `shipmaster wait` (item 142). Its answer names the file it changed.
- It runs the check of items 103 and 104 first, with the queue's item locks too, and refuses a card that cannot be marked ready. It moves the entry from `next` or `later`, or adds it when it is in no list. An entry already in `now` stays, and the answer says that nothing changed, so a second call is safe.
- It is the first command that writes a queue file, with the edit, the write and the lock of item 152. Only that one entry moves, and every other byte stays: comments, the form of the lists, CRLF line ends and a byte order mark. The result is checked in memory before anything is written, by item 152's checks and by the queue reader. The write takes the edit lock beside the queue file, keeps the file's mode, goes to the file that a link points to, and is one rename after a last read that finds the same bytes.
- It calls the parts that item 154 put on main before it (choice 19): the queue reader's check of a text and its rule for a project's name, the five refusal kinds and the session refusal, the one-line reason of item 152's edit (choice 18), and the check that takes the queue's project and item locks.
- A new document, `shipmaster-item-ready` v1, and the first refusals with item 154's five codes: `queue_file_not_listed`, `queue_project_unknown`, `item_not_ready`, `queue_file_changed` and `queue_write_failed`. Item 153's `installation_home_invalid` applies to this command as to `status`.

Order: after items 152, 153 and 154, which are on main: items 152 and 153 since e1f4789, and item 154, the first part of this item's split (choice 19), since fe04cfe. This item's tests and code call item 154. ADR-018 decision 11 puts this item right after item A1 (item 153); item 154 goes between them. Item A2 comes next; item 113 (`item unready`) later. This item's pre-RED gate first ran stacked on a prototype of item 154's GREEN, then again on main at fe04cfe, and its RED starts from that main.

Status: draft by Claude, 2026-12-21, adapted to ADR-018 on 2026-12-22, and its pre-RED gate run again on main at fe04cfe on 2026-12-22, once item 154 was merged. The first draft was written before ADR-018 and gated on a prototype of item 152, not on the merged one. This version applies every change that ADR-018 decision 11 lists for item 106, and its pre-RED gate ran again the same day in a scratch clone of main at e1f4789, which holds the merged items 152 and 153: this item's RED, then its GREEN, with every case as below. The gate measured 533 added product lines, 725 at the factor 1.36, 10 under the limit, so the item split the same day (choice 19): the gate's tests and code were partitioned, with no new behavior, into item 154's RED and GREEN and then this item's RED and GREEN, stacked in a second scratch clone of e1f4789. Item 154 then merged as fe04cfe with a GREEN that differs from that prototype: the app's private `judge` takes the item file already loaded and its card already judged, and reads the item's state and the file's anchor for the project it is given (item 154, choice 5; choice 8 here), and `QueueFile::check_text` canonicalizes the path it is given. So the gate ran a third time, in a scratch clone of main at fe04cfe: this item's RED, the same tests, then its GREEN, the prototype's product code with one wrapper added for the real `judge`. The facts below on the cases and the lines (1, 2, 3 and 10) are that third run's; the built program of facts 5 to 9 is the first run's GREEN, the unsplit gate on e1f4789, so its `check_text` and `judge` are that run's, not main's; those facts were not driven again on fe04cfe, where cases 1 to 14 pass and reach the paths that the real item 154 changed. "Run" below means that gate, on macOS only, with real git and fakes of `gh`, `shipcraft` and the agents, which no case calls. "Read" means read in the code, not run. The built program was driven with `SHIPMASTER_HOME` set to scratch folders and with a scratch `HOME` (facts 5 to 9). Each change from the first draft, and why: A first run on the branch `item/106-item-ready` (PR 241) was closed without a merge: two locked cases broke the list rules of `wait` (a project `q` whose path was the home folder, and an "empty" list written as a comment line), and the GREEN bent the search to pass them. The run starts over on `item/106-item-ready-2`, with the list rules stated under "Facts that keep the RED right" and checked in case 5.
- the search (choices 2 and 3, L2): ADR-018 decision 11. The installation queue comes first, and on it `<project>` names a project of that queue whatever the working folder. With no installation queue the first draft's search and texts stay, but for the end of the `Next:` lines;
- `queue_file_not_listed` keeps its code; its four `Next:` lines also name `shipmaster queue import` and `shipmaster project add`, and the refusal with no list names the installation queue first (choice 4): ADR-018 decision 11;
- a bad `SHIPMASTER_HOME`, or a link in the installation's place, is refused with item 153's `installation_home_invalid`, before the list (choice 5): ADR-018 decision 11 and item 153 choice 5;
- an installation queue that the queue reader refuses gives the reader's own refusal and the list is not read (choice 6): item 153 choice 7;
- the printed `shipmaster status` names no file for the installation queue, and the printed `shipmaster start` keeps it until item A2 (choice 7). ADR-018 decision 4 says that `next_command` names no file for the installation queue; on main, `shipmaster start` with no file prints its usage line (fact 4), so a `start` with no file would send the person to a usage error. This follows item 153 choice 10 and its L5: a printed command drops the file only when that command reaches the installation queue. Item A2, which lets `start` reach it, drops the file from this command too;
- the refusal codes come after `installation_home_invalid`, so there are 34 kinds, not 33: item 153 added one (item 154, case 1);
- the `not TOML` reason of item 152 is one line (choice 18), the follow-up of item 152's review, built by item 154;
- three new cases (12 to 14) for the installation queue; the case for the one-line reason is item 154's (its case 2). The golden file does not change: its `file` and `next_command` stay the listed file's;
- the fixture keeps the listed file. Since the mechanical change of ADR-018 decision 9, its `clean_command` sets `SHIPMASTER_HOME` to a folder that does not exist, so every case of the first draft reaches the list, as before.

- choice 1: open questions (e), (h) and (j) of ADR-013 were answered for this item on 2026-12-21 by the orchestrating session, under the owner's standing delegation for the orq items. ADR-018 open question (f) answered (e) again: a person does not type the queue file, and `item ready` finds it by the order of decision 4, which includes the search of `wait`. Item 152 built (h) and the first two parts of (j); this item builds the third: the answer names `shipmaster start` when no queue runs (choice 13). A later item can change each.
- choice 2: the order (ADR-018 decision 4 without step 1, since the command takes no file): inside an agent session, a refusal before anything is read (choice 9); else the data folder of item 153 (`find::data_folder`); else, when `<data>/queue/queue.toml` exists (`find::installation_file`, item 153 choice 5), that file; else item 142's search, while the list exists (decision 7); else a refusal. The command reuses item 153's `find::queue_for` with the list allowed, as `status`, `pending` and `wait` do. The CLI entry reads `SHIPMASTER_HOME`, `HOME` and `XDG_DATA_HOME` and gives them to the app (ADR-018 decision 2; item 153's case `only_the_entry_point_reads_the_home_variables`).
- choice 3: on the installation queue, `<project>` names a project of that queue, and the working folder does not matter: the command works from any folder. On the list's fallback, the working folder must be inside a project of the file, any project, as for `wait` (L2). With no installation queue the behavior is the first draft's.
- choice 4: `queue_file_not_listed` is the code of every refusal of the list: no list, an empty list, a list that cannot be read, no listed file that names the project of the working folder, and more than one. Each `Next:` line ends with `; or give shipmaster an installation queue: shipmaster queue import moves a listed queue file there, and shipmaster project add <path> adds a project to it`. The refusal with no list or an empty one names the installation queue first. With no home it names the list as `$HOME/.shipmaster/queues`; with no data folder (no `SHIPMASTER_HOME` and no usable `HOME`) it names the installation queue as `queue/queue.toml in shipmaster's data folder`. These texts name `shipmaster queue import` and `shipmaster project add` before items C and B build them (L13). The three refusals of the list made by item 142's `find::queue_file` keep their What and Why lines, which name only the list: they say what the list holds, which is the reason of the refusal, and changing them would change the texts of `status`, `pending` and `wait` too, which ADR-018 leaves to item E. So the installation queue comes in their `Next:` line only. The refusal with no list, which is this item's own text, names it first in its What and Why lines.
- choice 5: item 153's refusals apply as they are: a `SHIPMASTER_HOME` that is not an absolute path, empty included, or a data folder, `queue` folder or `queue.toml` that is a link or not of its kind, is refused with `installation_home_invalid` and its texts, byte for byte, under `--json` with `command` `item ready`. The list is not read. Usage and the session come before it.
- choice 6: an installation queue that the queue reader refuses gives the reader's own refusal (`queue_file_invalid` and the others), as for the file typed, and the list is not read (item 153 choice 7). A listed file that the reader refuses stays a line the search cannot use, as in the first draft (L3).
- choice 7: the texts of the installation queue: the printed `shipmaster status` has no file (in `next_command`, the second line of the text view when a queue runs, and the `Next:` line of `item_not_ready`); the printed `shipmaster start` keeps the file, quoted, until item A2 (L5). The lines that say which file was changed name it, as `status of <file>` does.
- choice 8: the check runs before the edit, for an entry in `now` too, so an entry whose item has started since is refused with `item_not_ready` and nothing is written. It is the check of items 103 and 104 on the folder of the project in the queue file, with the project's name and the item locks of `<file>.orq/items` (item 104, L1): the item file is loaded and judged as `item check` does, and its state is read by the app's private `judge` that item 154 made for it (item 154, choice 5), which takes the queue's project, the folder being its path, and the item locks. It runs once, before the edit lock (L17). A held item lock gives `item_started` with `a shipmaster queue holds its item lock`; an item lock that cannot be read gives `its item lock cannot be read`. `item check` reads no item lock, so its output does not change: for an item that a queue runs it still says that the card can be marked ready. So the `Next:` line of `item_not_ready` names both `shipmaster item check <quoted path> <id>` and `shipmaster status`, with the file for a listed one, which shows the queue's runs.
- choice 9: the refusals come in this order: `argument_not_utf8` (with the arguments, as for every command), usage, `item_in_agent_session`, `installation_home_invalid`, `queue_file_not_listed`, the queue reader's codes, `queue_project_unknown`, `item_file_missing` and `item_file_ambiguous` (the check's, as they are), `item_not_ready`, `queue_write_failed` (the lock, the read under the lock, the move, the check in memory, the write), `queue_file_changed`. The reader's codes also come after `item_not_ready` when the file changes while the call waits for the lock.
- choice 10: an entry in no list is added at the end of `now` as `"<project> <id>"`. A person who wrote a card with `item new` then needs no hand edit. The answer says that it was in no list, and `from` is `null`. ADR-013 section 3 says that `item ready` takes an entry from `next` or `later`; adding one that is in no list goes beyond that sentence and does not go against it.
- choice 11: a file with no `now` list is refused with `queue_write_failed` (`it has no now list; add now = [] to its [queue] table`). Adding a key or a table would be an edit outside the lists, which the check in memory refuses.
- choice 12: the entry is found by its two words, as the reader splits them, in any string form, and moves as it was written (item 152 choice 3). The edit is item 152's `move_to_now` (its choice 4); this item reads the file under the lock, refuses it when it is not UTF-8, and gives `move_to_now` its text, a byte order mark included. The check in memory is item 152's two checks and a third here: the queue reader (`QueueFile::check_text`, item 154, every check of `read`, 1 MiB included) accepts the result and its entries are the old ones but for the move.
- choice 13: the answer's second line names `shipmaster status` when a `shipmaster queue` holds the queue lock, since that queue reads the change at its next plan, unless it plans no more (it runs with `--once`, or it stopped starting items); else `shipmaster start <quoted file>`, since a queue that had nothing to start has ended (ADR-013 section 4). The file goes through `pending_shell_quote`.
- choice 14: the lock is item 152's `QueueEditLock` on `QueueSpec::folder()`, so `<file>.orq/queue-edit.lock`, also for the installation queue (`<data>/queue/queue.toml.orq/queue-edit.lock`, ADR-018 decision 1). A call waits at most 10 s for another one, then refuses. It never takes `queue.lock`: it only probes it, after the write, for the answer. The write is item 152's `replace_file`, given the canonical path. An entry in `now` already does not write the queue file, and makes nothing beside it but the edit lock (with `<file>.orq`, mode 0700, when missing). These are the only writes; nothing else writes the data folder (fact 6).
- choice 15: moved to item 154 (its choice 4): `item check` leaves out `anchor_behind` when a block is `item_finished`. This item does not change `item check`.
- choice 16: `<project>` must be a project's name by the reader's rule (1 to 40 of `a` to `z`, `0` to `9` and `-`, starting with a letter or digit; item 154's `is_project_name`), else usage. So a refusal never prints a control character from it.
- choice 17: `item ready` is read like `item new` (item 105, choice 12): when the first word after `item` that does not start with `-` is `ready`, a usage error and a refusal of an argument that is not UTF-8 name `item ready`. `item`, `item show` and the rest keep item 103's usage line.
- choice 18: the item-152 follow-up, built by item 154 (its choice 3): item 152's `Unchecked("not TOML: ...")` is one line, `not TOML: ` followed by the words of `TomlError::message()` joined by one space, for the file before the edit and for the result. This item prints it on the Why line of `queue_write_failed`; for the `,` at the start of a line (case 6) it is ``not TOML: invalid array expected `]` ``.
- choice 19: the split. The gate of this contract measured 533 added product lines, 725 at the factor 1.36, under the limit of 735 by 10. Item 152's GREEN came in 18% over its expected size, so this item would likely stop above the limit after its RED. It split in two before its RED, both parts measured in the same gate: item 154 (99 added, 135 measured, 6 cases) holds the parts that need no command, and this item keeps the command (436 added, 593 measured, 15 cases). The seam is not even. The command does not split further without a part that writes the queue file without the checks before the write, or one that prints texts the other part changes: the parts specific to the installation queue are about 40 lines, and the list's fallback about 60, so either cut leaves one part near 470 lines. Both parts keep the golden file on the listed file (ADR-018 decision 11). The orchestrating session gave the first part the id 154, the first free id. Run again on main once item 154 merged (fe04cfe), this item adds 451 lines, 613 measured (fact 10): the 15 more are the wrapper that the real `judge` of item 154 needs.

Sources: ADR-018 (decisions 1, 2, 4, 7, 8, 9 and 11, open question f); ADR-013 (sections 3 and 4, "JSON documents", open questions e, h and j); items 103, 104 (L1), 105, 142, 143, 144, 152, 153 and 154; the follow-ups of items 152, 153 and 154; `docs/specs/spec-04-cli.md`, `spec-05-queue-and-limits.md` and `spec-06-environment-contract.md`.

## Discovery card

- Problem:
  - A card that `shipmaster item check` calls ready still waits for a person to open the queue file and move its entry to `now` by hand, and the desktop app cannot do it at all.
  - A hand edit can break the file or another entry, and nothing checks the card at that moment: an item that has started or is done can be put in `now` again.
- Success signal:
  - `shipmaster item ready <project> <id>` moves the entry of a card that can be marked ready to the end of `now` in the installation queue, from any folder, or, with no installation queue, in the listed file of the working folder's project, and says where it was and which queue file it changed.
  - After it, the bytes of the file differ only by that entry, also with comments, CRLF and a byte order mark; calls at once lose no entry; a card that cannot be marked, a bad `SHIPMASTER_HOME`, or a call inside an agent session writes nothing.
- Out of this item:
  - `item unready`, `--rev` and `stale_card` (item 113);
  - a queue file given on the command line (choice 1);
  - `shipmaster start`, `queue`, `answer` and `close` on the installation queue, and the file left out of the printed `start` (item A2);
  - `shipmaster project add` and `shipmaster queue import` themselves (items B and C);
  - adding a `now` list or a `[queue]` table to a file that has none (choice 11);
  - reordering `now` (ADR-013, "Out of this ADR");
  - the texts of `shipmaster wait` that still say to put the entry in `now` by hand (L10).
- Process:
  - RED stubs: none. The tests call no Rust name, only the command line; the names the GREEN calls beyond its own code are item 154's and item 152's, on main before this RED.
  - The RED adds the golden file `shipmaster-item-ready.json`, adds one sentence to the golden folder's README by hand, and commits them with the tests and the lock.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Read and run on main at fe04cfe: item 154's names are on main as its contract froze them (the five `refusal_code` constants and `RefusalCode` variants, 34 kinds, `refusal_arg::BLOCKED_BY`, `item_ready_session_refusal`, `SessionCommand::ItemReady`, `QueueFile::check_text` and `is_project_name`). The app's private `judge(project: &QueueProject, locks: &dyn ItemLocks, id, file, spec, card) -> ReadyMark` reads the item's state for the project, its folder being `project.path()`, and `check` loads and judges the card before it; so the GREEN puts that loading in a private `check_in(folder, project, id, named, locks)`, which `check` calls with a nameless project and `NoItemLocks`, its output unchanged. `QueueFile::check_text` canonicalizes the path it is given and maps a failure as `read` does (`queue_file_missing` when it is gone); this item gives it the canonical path it has just read. Item 152's names are on main as its contract froze them (`move_to_now`, `replace_file`, `QueueMove`, `MoveError`, `ReplaceError`, `QueueEditLock::new` and `hold`), and the lock's detail is `another shipmaster item ready held <lock> for <s> s`. Item 153's `HomeVars`, `data_folder`, `installation_file`, `queue_for` and `FoundQueue` are in `crates/shipmaster-app/src/find.rs`; `queue_for` gives `Ok(None)` inside an agent session, refuses a bad `SHIPMASTER_HOME` with `installation_home_invalid`, and with the list allowed falls back to item 142's `queue_file`, whose refusals have no code of their own.
2. Run, at this item's RED commit (a7c4966) on main at fe04cfe, the two test files of the cases: 14 failures and 1 pass, each failure on its first assertion: cases 1 to 14 on the usage line of `item check`, exit 2, where exit 0 or 1 is expected (case 9 on a call that does not succeed). Case 15 passes (a control). `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. The whole workspace at the RED commit: see fact 3.
3. Run, the whole workspace: at the RED commit, 1,895 passes (main's at fe04cfe, item 154's cases among them) and the 14 failures of fact 2 (one case of main, `shipcraft_deadline.rs` of the shipcraft adapter, failed once on its timing under the load of other builds and passed three runs alone); at the GREEN commit (4b6a8d4), 1,909 passes and no failure: those 1,895 and the 14 new cases (case 15 is changed in place). The test files at the GREEN commit are those of the RED commit, byte for byte, and those of the run on the prototype of item 154. `cargo fmt --check` and clippy with `-D warnings` passed at both. The product code at the GREEN commit is the prototype run's GREEN but for the wrapper of fact 1 (which item 154's prototype held as its `judge`, taking the folder) and for comments and lines of item 154 that are main's.
4. Run, by the built program of main at e1f4789: `shipmaster start` with no file, with an installation queue in `SHIPMASTER_HOME`, prints `shipmaster: usage: shipmaster start <file>`, exit 2; `shipmaster status` with no file reads the installation queue, exit 0. So the printed `start` keeps its file (choice 7). `shipmaster project add .` prints the usage line of `shipmaster run`, exit 2, and `shipmaster queue import` refuses with `queue file import cannot be read`, since `import` is read as a file (L13).
5. Run, by the built program at the GREEN commit, with `SHIPMASTER_HOME` set to a scratch folder `data home` that holds `queue/queue.toml`, from a folder outside every project: `item ready p1 901` moved the entry with its comment, the text named the installation file and `shipmaster start '<data>/queue/queue.toml'`; `--json` gave `file` the canonical installation file; a second call said `is already entry 3 of now`. The data folder then held only `queue/queue.toml` and `queue/queue.toml.orq/queue-edit.lock`. With a queue lock held in `queue.toml.orq`, the second line ended with `shipmaster status shows whether the entry has started`, with no file. A file with a byte order mark, CRLF, comments in and after the lists and no last line end: the bytes differed only by the moved line with its comment. A `SHIPMASTER_HOME` through a link in a parent folder: the canonical file was written and named, and the edit lock made beside it. The `,`-at-line-start form: `queue_write_failed` with ``the edited file failed the check in memory: not TOML: invalid array expected `]` ``, the file kept. A duplicate entry in the installation queue: the reader's `queue file ... is not valid`, exit 1. `p2`, not in the installation queue: `queue_project_unknown` naming the installation file. A branch `item/901-w`: `item_not_ready`, whose `Next:` line names `shipmaster status` with no file. No fake tool ran.
6. Run, by the built program: with `SHIPMASTER_HOME` naming a missing folder and a listed file, from the project's `docs/items`: the listed file moved, as in the first draft; from a folder outside the project: `queue_file_not_listed` with the new `Next:` line; with no list: the refusal that names `<data>/queue/queue.toml` first; `SHIPMASTER_HOME` empty and `rel`: `installation_home_invalid` in text and JSON, `command` `item ready`; `SHIPMASTER_SESSION=1` with a good installation queue, and `ORQ_SESSION` empty with `SHIPMASTER_HOME=rel`: `item_in_agent_session`. Nothing was made in the data folder by any refusal before the lock.
7. Run, by the built program: an edit lock of the installation queue held for 12 s by another process: `queue_write_failed`, `queue lock failed: another shipmaster item ready held <data>/queue/queue.toml.orq/queue-edit.lock for 10 s`, after 10 s, the file kept. An edit lock held for 3 s while an editor appended a comment to the file: the call waited, then moved the entry and kept the comment.
8. Run, by the built program: five `item ready` calls at once on the installation queue, for five entries of a multi-line `next`, one of them with a comment, 20 times: every call exit 0, all five in `now`, `next` empty and the comment kept each time.
9. Run, by the built program, the first draft's states on the listed file at the GREEN (cases 1 to 11 drive them): a draft card, a card that differs from `main`, a branch, a `merged` row, a held item lock in `<file>.orq/items`, an entry in `now`, the edit lock held for 1 s, a held queue lock, mode 0600 and a link in the list. Each gave the first draft's answer.
10. Run, against main at fe04cfe, the RED and the GREEN together add 451 product lines and remove 14 (`git diff --numstat`, files under `crates/*/src/`): the app 379 (`item.rs` 330, `find.rs` 32, `json.rs` 17), the CLI 58 (`item.rs` 50, `argv.rs` 8) and the core 14 (`item_ready.rs` 8, `ready_mark.rs` 6). The RED has no stub. At the factor 1.36 that is 613 expected lines, under the limit of 735 by 122. The run on the prototype of item 154 measured 436 added and 11 removed; the 15 more lines are the wrapper `check_in` of fact 1, which the real `judge` needs.
11. Read: `QueueSpec::folder()` is `<canonical file>.orq`; `shipmaster queue` holds `queue.lock` there for its whole life (item 030), and `QueueLockFile::probe` tells a held lock from a reader's (item 143). `ItemLockFiles::probe` reads `<folder>/items/<project>-<id>.lock` and calls it held when a shared lock cannot be taken. `find::queue_file` (item 142) reads each listed file with `QueueFile::read`, and a file that the reader refuses is a line it cannot use, whose reason ends the refusal's Why line (case 6).

## Behavior

### The command

`shipmaster item ready <project> <id> [--json]`:
- `<project>` is a project's name in the queue file (choice 16); `<id>` an item id (item 024). `--json` may stand anywhere after `item`, once or more. Any other argument that starts with `-` is a usage error, and so is another number of words.
- In order: an argument that is not UTF-8 (choice 17); usage; the session (refused when `SHIPMASTER_SESSION` or `ORQ_SESSION` is set, also empty); the data folder and the installation queue (choices 2 and 5); else the list (choices 3 and 4); the read of the queue file (choice 6); the project in it; the check (choice 8); the lock (choice 14); the file read again under the lock, the move and the check in memory (choice 12); the write; the probe of `queue.lock` (choice 13).
- An entry in `now` already: the queue file is not written (the same bytes, the same file), and nothing is made beside it but `<file>.orq/queue-edit.lock` when it is missing.
- It writes the queue file and `<file>.orq/queue-edit.lock` (with `<file>.orq` when missing), and nothing else. It calls git to read, as `item check` does, and no `gh`, `shipcraft` or agent.
- Exit 0 when the entry is in `now`; 1 on a refusal; 2 for usage.

### The text view

On stdout, on exit 0, two lines. The first is one of:

```text
shipmaster item ready: moved "<project> <id>" from <list> to the end of now in <file>; it is entry <n> of now
shipmaster item ready: added "<project> <id>", which was in no list, to the end of now in <file>; it is entry <n> of now
shipmaster item ready: "<project> <id>" is already entry <n> of now in <file>; nothing changed
```

The second is one of:

```text
Next: a shipmaster queue runs on <file> and reads it at its next plan, unless it plans no more (it runs with --once, or it stopped starting items); <status> shows whether the entry has started
Next: no shipmaster queue runs on <file>; run shipmaster start <quoted file> to start it
```

`<list>` is `next` or `later`, `<n>` the place in `now` from 1, `<file>` the queue file's canonical path with its control characters dropped, `<quoted file>` the same through `pending_shell_quote`. `<status>` is `shipmaster status` for the installation queue and `shipmaster status <quoted file>` for a listed file (choice 7). The entry is shown as `"<project> <id>"` with one space, whatever its form in the file.

### Docs (the GREEN's edits)

- `docs/specs/spec-04-cli.md`:
  - a bullet for `shipmaster item ready` after the one of `shipmaster item new`: the order (the installation queue as `status` finds it, else the list from the working folder), the check with the item locks, the move and its three cases, the bytes it keeps, the check in memory, the lock and its wait, the write by one rename, the one window of an editor's save, the refusal of a file with no `now`, the text view, the document, the exits, the codes in their order and the usage line;
  - the golden files sentence gains `shipmaster-item-ready` v1 (item 106);
  - the sentence of the commands that print one document under `--json` gains `shipmaster item ready`;
  - "What shipmaster writes" gains a line before the one of `<P>` and `item new`: "`<Q>` itself, only on `shipmaster item ready`: one entry moved to the end of `now`, by a rename over the file a link leads to from `.<name>.shipmaster-<pid>.tmp` in its folder, which a failed step removes; and `<Q>.orq/queue-edit.lock`, with `<Q>.orq` made with mode 0700 when it is missing; `<Q>` is the installation queue, `<data>/queue/queue.toml`, or a listed file (item 106)."
- `docs/specs/spec-05-queue-and-limits.md`: "shipmaster reads the file and never writes it." becomes "shipmaster reads the file and writes it only on `shipmaster item ready`, which moves one entry to the end of Now and keeps every other byte (item 106)."; the list of commands refused inside an agent session gains `shipmaster item ready` (item 106); "The ready card" gains, after the sentence of item 104, the command, the queue it finds (the installation queue, else the listed file), its lock, its check in memory, the one rename after the last read, and the window: "One window stays: an editor that saves between that last read and the rename loses its save (item 106)."
- `docs/specs/spec-06-environment-contract.md`: "Never: a merge (ADR-009), a move of `main` (spec-05), or a write to the queue file." becomes a line for the queue file ("only `shipmaster item ready`, which moves one entry to the end of Now in the installation queue or a listed file (item 106), and `<file>.orq/queue-edit.lock`") and "Never: a merge (ADR-009), a move of `main` (spec-05), or any other write to the queue file."
- `README.md`: "shipmaster never writes the file: move entries by hand." becomes "shipmaster writes the file only on `shipmaster item ready <project> <id>`, which moves a ready card's entry to the end of `now` in the installation queue, or in the listed file of the working folder's project, and keeps every other byte; move the other entries by hand."; a line for `shipmaster item ready` in Commands, after `shipmaster item new`; the command in the sentence on `--json`.
- `docs/adr/adr-013.md`: "Implementation at main" names items 105, 152, 154 and 106 (`shipmaster item ready`, which calls item 152's edit and item 154's parts) as built and items 112 to 114 as files with a title only; the command table's row is `shipmaster item ready <project> <id>`; the sentence on `<file>` says that `item ready` takes none and finds the queue by ADR-018 decision 4 (open question e); open question (e) ends with "Answered on 2026-12-21 by the orchestrating session, under the owner's standing delegation for the orq items, and again by ADR-018 open question (f) (item 106); a later item can change it."; in section 4, "A queue that runs sees the change at its next plan." becomes "A queue that runs sees the change at its next plan, unless it plans no more: one started with `--once`, or one that stopped starting items (item 106)."
- The golden folder's README is the RED's (Process).

## Frozen interface

The command line, its texts, its exits and the document are frozen. This item's tests call no Rust name: they reach the behavior through the command line and check the codes as strings. The Rust names below are on main before this RED (item 154's and item 152's), and the GREEN calls them as they are:

```rust
// shipmaster_core::refusal_code (item 154, as it is on main)
pub const QUEUE_FILE_NOT_LISTED: &str = "queue_file_not_listed";
pub const QUEUE_PROJECT_UNKNOWN: &str = "queue_project_unknown";
pub const ITEM_NOT_READY: &str = "item_not_ready";
pub const QUEUE_FILE_CHANGED: &str = "queue_file_changed";
pub const QUEUE_WRITE_FAILED: &str = "queue_write_failed";
// shipmaster_core::RefusalCode has QueueFileNotListed, QueueProjectUnknown, ItemNotReady,
// QueueFileChanged and QueueWriteFailed at the end of ALL (34 codes), item 154's.

// shipmaster_adapter_item_files (item 152, as it is on main)
pub fn move_to_now(text: &str, project: &str, item: &str) -> Result<QueueMove, MoveError>;
// MoveError::Unchecked's text for a text that does not parse:
// "not TOML: " + the words of toml_edit's TomlError::message() joined by one space
// (choice 18, item 154)
```

The usage line, on stderr, exit 2; under `--json` the `shipmaster-error` document with `command` `item ready` and `code` `usage` on stdout:

```text
shipmaster: usage: shipmaster item ready <project> <id> [--json]
```

The refusals, on stderr in three lines, exit 1; under `--json` the `shipmaster-error` document with `command` `item ready`, `by` `shipmaster`, and these codes and `args`. `<file>` is the queue file's canonical path with its control characters dropped (also in `args`), `<list>` the path of the list (`$HOME/.shipmaster/queues` with no home), `<installation>` the installation queue's path as item 153 names it (`<data>/queue/queue.toml`, with a last `/`, `.` parts and `//` dropped), or `queue/queue.toml in shipmaster's data folder` when there is no data folder, `<path>` the project's folder, `<quoted path>` and `<quoted file>` the same through `pending_shell_quote`, `<status>` as in the text view, `<codes>` the codes of the blocks joined with `, `, `<texts>` their texts joined with `; `, and `<give>` this text:

```text
; or give shipmaster an installation queue: shipmaster queue import moves a listed queue file there, and shipmaster project add <path> adds a project to it
```

```text
shipmaster refused: shipmaster item ready does not run inside an agent session that shipmaster started
Why: SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person
Next: run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item ready again

shipmaster refused: shipmaster item ready finds no installation queue and no queue file in <list>
Why: it uses the installation queue, <installation>, when it exists, else the one file of that list that names the project of the working folder, as shipmaster wait does, and there is neither
Next: run shipmaster start <file> once with the queue file's path, which adds it to the list and starts its items, then run shipmaster item ready again from the project's folder<give>

shipmaster refused: project <project> is not in queue file <file>
Why: shipmaster item ready moves an entry of a project the queue file names, and it names <names>
Next: name one of its projects, or add [projects.<project>] to the queue file

shipmaster refused: item <id> of project <project> cannot be marked ready: <codes>
Why: <texts>
Next: run shipmaster item check <quoted path> <id> and <status> to see what blocks it, fix that, then run shipmaster item ready <project> <id> again

shipmaster refused: shipmaster item ready cannot write queue file <file>
Why: <reason>
Next: fix what the Why line says, then run shipmaster item ready again; the queue file is as it was

shipmaster refused: queue file <file> changed while shipmaster item ready wrote it
Why: it was read again just before the rename and its bytes differ, so a save came in between; shipmaster wrote nothing
Next: run shipmaster item ready <project> <id> again
```

In the second refusal, `<file>` in the `Next:` line is the literal text `<file>`. The other refusals of the list are item 142's What and Why, with the code `queue_file_not_listed` and these `Next:` lines, which name no file argument:
- the list cannot be read: `fix the list, then run shipmaster item ready again<give>`;
- no listed file names the project of the working folder: `run shipmaster item ready from the folder of a project the queue file names; if the list does not have the file, shipmaster start <file> adds it, and also starts its items<give>`;
- more than one does: `remove every line that leads to the old one from the list, then run shipmaster item ready again<give>`.

Item 153's three refusals with the code `installation_home_invalid` (`SHIPMASTER_HOME is "<value>", not an absolute path`, `the installation queue <data>/queue/queue.toml cannot be used`, and the Windows one) come as item 153 freezes them, with `args` `{"path"}` (`{}` for Windows) and `command` `item ready`. The queue reader's refusals of the installation queue come as for the file typed.

| Code | `args` |
|---|---|
| `item_in_agent_session` | `{}` |
| `installation_home_invalid` | `{"path"}`, as item 153 |
| `queue_file_not_listed` | `{}` |
| `queue_project_unknown` | `{"file", "project"}` |
| `item_file_missing`, `item_file_ambiguous` | as for `item check`, `path` being the project's folder |
| `item_not_ready` | `{"file", "project", "item", "blocked_by"}`, `blocked_by` the codes joined with `, ` |
| `queue_write_failed` | `{"file"}` |
| `queue_file_changed` | `{"file"}` |

The `<reason>` of `queue_write_failed` is one of `it has no now list; add now = [] to its [queue] table`, `the edited file failed the check in memory: ` followed by what failed (item 152's `Unchecked` text, one line by choice 18, the queue reader's `Why`, or `the queue reader sees another change`), `project <project> left the file meanwhile`, `it is not UTF-8 text`, `reading it failed: ...`, the lock's line (`queue lock failed: ` followed by one of the details of item 152's `hold`, such as `another shipmaster item ready held <lock> for 10 s` or `cannot take <lock>: ...`), or the write's (item 152's `Failed` texts, each followed by the operating system's words). The tests check the first one and ``the edited file failed the check in memory: not TOML: invalid array expected `]` `` exactly.

The document `shipmaster-item-ready`, version 1, on stdout under `--json` on exit 0, stderr empty, keys sorted and pretty as every v1 document:

| Key | Type | Meaning |
|---|---|---|
| `schema`, `version` | `"shipmaster-item-ready"`, `1` | |
| `file` | string | the queue file's canonical path; for the installation queue, `<data>/queue/queue.toml` canonical |
| `project` | string | the project's name |
| `item` | string | the id |
| `from` | string or null | `next`, `later` or `now`, where the entry was; `null` when it was in no list |
| `changed` | boolean | `false` exactly when `from` is `now` |
| `position` | integer | the entry's place in `now` afterwards, from 1 |
| `queue_runs` | boolean | a `shipmaster queue` held the queue lock after the write |
| `next_command` | string | the command of the `Next:` line: `<status>` when `queue_runs`, else `shipmaster start <quoted file>` |
| `text` | string | the first line of the text view |

Facts that keep the RED right:
- Names the tests call beyond the command line: none (the codes are checked as strings). Item 154 gives the GREEN the five `refusal_code` constants, `QueueFile::check_text`, `is_project_name`, `item_ready_session_refusal`, `SessionCommand::ItemReady`, `refusal_arg::BLOCKED_BY` and the app's private `judge(project: &QueueProject, locks: &dyn ItemLocks, id, file, spec, card)`, which reads the item's state with the folder from `project.path()` (fact 1). Everything else is the GREEN's choice behind the command line (in the gate: `ItemReady`, `item::ready` taking the data rule and `HomeVars`, `item::is_project_name`, and the private `item::check_in` that loads and judges the card before `judge`, in the app; `find::GIVE_INSTALLATION`; `json::item_ready_document`; `tool_line`, `ITEM_READY_SCHEMA` and `ITEM_READY_VERSION` in the core; the reasons of a held or unreadable item lock in `ready_mark.rs`). The entry layer reaches the adapters through the app only (`app_surface.rs`), and only the CLI reads the three variables (item 153's `home_variables.rs`).
- On main at fe04cfe, `shipmaster item ready ...` gives item 103's usage line, exit 2 (fact 2). Each case fails on an exit code or a usage line of its own, not on a missing name.
- The CLI cases build their fixtures with `crates/shipmaster-cli/tests/fixtures/run_support.rs` (`#[path = "fixtures/run_support.rs"] mod support;` and `include!("fixtures/me.rs")`). The fixture is a repository on `main` with a code commit and the complete cards of items 901 to 904 anchored there, `bin` with a `git` that runs the real one and fakes of `shipcraft`, `gh`, `codex` and `claude` that write a `ran` file and exit 97, and `PATH` set to `bin` alone. The listed queue file is `<root>/my queues/q.toml`, in a folder with a space, so `pending_shell_quote` always quotes it; `<root>/home/.shipmaster/queues` lists it. `clean_command` sets `HOME` to `<root>/home`, `SHIPMASTER_HOME` to `<root>/shipmaster-home`, which is never made, and removes `XDG_DATA_HOME`, `ORQ_SESSION` and `SHIPMASTER_SESSION`. The installation cases (12 to 14) set `SHIPMASTER_HOME` to `<root>/data home` after `clean_command`, and write `<root>/data home/queue/queue.toml`.
- A held item lock is `<file>.orq/items/p1-<id>.lock`, made by the case and held with `File::try_lock`. A running queue is shown by holding `<file>.orq/queue.lock` the same way.
- The card of `# Item 901: A person reads the card` alone has 13 gaps.
- The golden rules (`crates/shipmaster-cli/tests/fixtures/json-v1/README.md`): only a behavior item's RED edits a golden file, by hand. The RED adds `shipmaster-item-ready.json`: item 901 moved from `next` (`["p1 901"]`) to the end of `now` (`["p1 900"]`) in the listed file, so `position` 2, `queue_runs` false, `file` `<root>/my queues/q.toml` and `next_command` `shipmaster start '<root>/my queues/q.toml'`. The README gains one sentence after the one on `shipmaster-item-new.json`: "`shipmaster-item-ready.json` is what `shipmaster item ready <project> <id> --json` prints, version 1, for the fixed input of `crates/shipmaster-cli/tests/item_ready.rs`: the ready card of item 901 moved from `next` to the end of `now`, in a queue file in a folder with a space and with no queue running (item 106)."
- Case 15 passes at RED: the RED adds the file and the name in one commit. It is a control changed in place.
- The list of queue files (`~/.shipmaster/queues`) is read as `status`, `pending` and `wait` read it: one absolute path per line, with no comment syntax (a line such as ` # x` is a path that is not absolute), and a file one of whose projects holds the list (its folder or its `.orq` folder holds the list) is not used (item 142 choice 5). The cases keep to both: an empty list is a file with no line (`""` or `"\n"`), and every project a case adds, such as `q` in case 2, has a path outside the home folder and outside every folder that holds the list. Case 5 also checks the second rule: with the list naming only a file whose project `h` has the home folder as its path, `item ready` refuses with `queue_file_not_listed` and the file's bytes stay, as `wait` refuses it.

Unchanged: every other command, line, exit code and key; `item check`'s usage line, refusals, document and texts, as item 154 leaves them; `shipmaster status`, `pending`, `wait` and `watch`, and the list's texts for them; the queue reader's rules; item 153's texts.

## Acceptance criteria (countable)

The cases are 1 to 15, in the order of the files. Case 15 is a locked case changed in place. The others are new.

In `crates/shipmaster-cli/tests/item_ready.rs` (new):

1. `the_json_document_matches_its_golden_file`: byte for byte after `<root>`. Fails at RED: exit 2.
2. `a_ready_card_moves_from_next_or_later_to_the_end_of_now`: a multi-line file with comments: 901 from `next` (the two lines of the text view), 903 from `later` (`from`, `changed`, `position`, `queue_runs`, `next_command`), and the whole file after, its comments kept; then 904 in no list, while project `q`'s `"q 904"` is in `later`: added, and only that line differs. Fails at RED.
3. `an_entry_already_in_now_stays_and_nothing_changes`: `"p1  902"` (two spaces) and `"p1 901"` in `now`, twice each, in text and JSON: `is already entry 2 of now`, `from` `now`, `changed` false; the same bytes and the same inode. Fails at RED.
4. `a_card_that_cannot_be_marked_is_refused_and_nothing_is_written`: four rows (gaps, a file that differs with an anchor not on `main`, a branch, a merge for an entry in `now`), each in text and JSON with its `args`; then a held item lock beside the queue file (`a shipmaster queue holds its item lock`), and once let go, moved. Fails at RED.
5. `it_finds_the_queue_file_as_wait_does`: with no installation queue: no list and an empty list (a file with no line) (the exact refusal that names `<root>/shipmaster-home/queue/queue.toml`, then `queue_file_not_listed`); no `HOME` and no `SHIPMASTER_HOME` (its What and Why lines); a working folder in no project of the file (its `Next:` line); two listed files that name the project (its exact `next`); a link in the list, run from `docs/items`: the target written, the link kept, the text naming the canonical file; a list naming only a file whose project `h` has the home folder as its path: `queue_file_not_listed`, the file unchanged, as `wait` refuses it. Fails at RED.
6. `a_project_or_file_it_cannot_use_is_refused`: `p2` (the exact refusal, `args`); a missing item file (`item_file_missing`); a file with no `now` (`queue_write_failed`, its `what`, `why` and `args`); the `,`-at-line-start form (`queue_write_failed`, the exact one-line `why`); a listed file that names an entry twice (`queue_file_not_listed`, whose `why` ends with the reader's reason); the file unchanged each time. Fails at RED.
7. `a_call_in_another_form_gets_the_usage_line`: 9 forms (below), each in text and with `--json`; a project that is not UTF-8 (exit 1) and the same under `--json` (`argument_not_utf8`, `command` `item ready`); `-\xff`: usage; the file unchanged. Fails at RED: the usage line of `item check`.
8. `inside_an_agent_session_it_refuses_before_it_reads`: four settings, each with a listed project and with a project and id that are not there, in text and JSON; too few words is still usage; no `<file>.orq` made and the file unchanged. Fails at RED.
9. `two_calls_at_once_both_land_and_a_held_edit_lock_is_waited_for`: four calls at once for four entries of a multi-line `next`, 10 times: all four in `now` and `next` empty; then the case holds `queue-edit.lock` for 1 s: the call waits and moves the entry. Fails at RED.
10. `a_running_queue_keeps_its_lock_and_the_answer_says_so`: while the case holds `queue.lock`: the two lines with `shipmaster status <quoted file>`, `queue_runs` true; `queue.lock` still held after; once let go, `queue_runs` false. Fails at RED.
11. `the_file_keeps_its_mode_its_link_and_every_byte_outside_the_edit`: a file with a byte order mark, CRLF, comments around and inside the lists, a commented last entry with no `,`, no line end at the end, mode 0600, listed through a link: the exact bytes after, mode 0600, the link kept, and beside it only `q.toml.orq/queue-edit.lock` new. Fails at RED.
12. `the_installation_queue_comes_first_from_any_folder`: an installation queue and a listed file that both name `p1`: from a folder outside every project, the two exact lines naming the installation file and `shipmaster start <quoted file>`, the bytes after with the comment moved, the listed file unchanged, and the data folder holding only `queue/queue.toml` and `queue/queue.toml.orq/queue-edit.lock`; while the case holds the installation's `queue.lock`, from the home folder, the second line with `shipmaster status` and no file, and from the project `--json` with `file`, `from` `null`, `position` 4, `queue_runs` true and `next_command` `shipmaster status`; once let go, `next_command` `shipmaster start <quoted file>`; a `SHIPMASTER_HOME` through a link in a parent folder: `file` the canonical file, which is the one written. Fails at RED.
13. `on_the_installation_queue_the_project_is_a_name_of_that_queue`: the listed file names `p2` and the installation queue does not: `queue_project_unknown` naming the installation file; a branch: `item_not_ready`, whose `Next:` line names `shipmaster status` with no file; no `queue.toml.orq` made by these; a duplicate entry: the reader's `queue_file_invalid` and its `why`; no `now`: `queue_write_failed` with `args.file` the installation file; each file unchanged and the listed file never written. Fails at RED.
14. `a_bad_shipmaster_home_is_refused_before_the_list`: `SHIPMASTER_HOME` empty, `relative` and `./relative`, with a listed file that fits and a folder `relative/queue` in the working folder: item 153's exact refusal and `args.path`; usage before it; `item_in_agent_session` before it; a link in place of the data folder: item 153's exact refusal naming the link; the installation file, the listed file and the data folder unchanged, and no `q.toml.orq` made. Fails at RED.

In `crates/shipmaster-cli/tests/json_names.rs` (changed in place):

15. `the_golden_files_are_the_shipmaster_documents_named_for_their_schema`: the list gains `shipmaster-item-ready.json`, after `shipmaster-item-new.json`. Passes at RED (fact 2).

### The rows

- Case 7's forms: `item ready`; `item ready p1`; `item ready p1 901 x`; the id `9-01`; the projects `P1` and `p_1`; `--bogus` after, `-x` before, and `--json=1` between. With `--json` added, each gives the usage document. Each was checked against the real rules: `9-01` is not an item id (item 024) and `P1` and `p_1` are not project names (the reader's `is_name`).
- Case 8's settings: `SHIPMASTER_SESSION=1`, `SHIPMASTER_SESSION=` (empty), `ORQ_SESSION=1` and `ORQ_SESSION=`.
- Case 14's values: `""`, `relative` and `./relative`, none of them absolute.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 2 and 3). Only case 15 of the older files changed, in place. Near this item, and as they are: item 154's cases (`refusal_kinds.rs` of the core, `queue_edit_one_line.rs` and `queue_file_check_text.rs` of the reader, `item_ready_session.rs` of the app, `item_check_done.rs` of the CLI); item 103's `item_check.rs` (its usage case keeps `item` alone and `item show` on the usage line of `item check`), item 104's `item_check_main.rs`, item 105's `item_new.rs`, `argv_utf8.rs`, `json_errors.rs`, `json_snapshots.rs`, `session_guard_names.rs` (it lists the commands of item 073 and does not need `item ready`, which item 105's form follows), item 142's `find_queue_file.rs` (the search's texts for `status`, `pending` and `wait`), item 144's `wait.rs`, item 153's `installation_queue.rs` of the CLI and `data_folder.rs` of the app; `ready_card.rs` and `ready_parts.rs` of the core; `queue_file*.rs` and `queue_paths.rs` of the reader; item 152's `queue_edit.rs` (its `not TOML: ` case checks the prefix only) and `queue_edit_lock.rs`; `queue_lock.rs`, `queue_lock_probe.rs`, `item_lock_files.rs` and `item_lock_list.rs` of the journal adapter; the arch tests, `app_surface.rs` and item 153's `home_variables.rs` included.

| Boundary | Cases |
|---|---|
| The golden files | 1, 15 |
| The one-line `not TOML` reason on the Why line | 6 |
| From `next`, from `later`, from no list, another project's entry | 2 |
| Already in `now`, twice, any form of the words | 3 |
| What blocks the mark, a held item lock | 4 |
| The list's fallback, a link, a folder inside the project | 5 |
| A project not in the file, a missing card, no `now`, a duplicate | 6 |
| Usage, an argument that is not UTF-8 | 7 |
| Inside a session, before any read | 8, 14 |
| Calls at once, a held edit lock | 9 |
| A running queue | 10, 12 |
| The bytes, the mode, the link, what it writes beside | 11, 12 |
| The installation queue first, from any folder | 12 |
| `<project>` names a project of the installation queue | 13 |
| A bad `SHIPMASTER_HOME` before the list | 14 |

## Items 152, 153 and 154 (as they are on main)

This item calls these names of item 152, as its contract froze them: `move_to_now`, `replace_file`, `QueueMove`, `MoveError`, `ReplaceError`, `QueueEditLock::new` and `hold` (fact 1). `NoNow` becomes the `queue_write_failed` reason of choice 11, `Unchecked` and the queue reader's refusal of the result the reason `the edited file failed the check in memory: ...`, `Changed` the refusal `queue_file_changed`, `Failed` and the errors of `hold` the other reasons of `queue_write_failed`. Item 154 changed one expression of item 152's code (choice 18); this item changes none of item 152's code.

It calls these of item 154: `QueueFile::check_text`, `is_project_name`, `item_ready_session_refusal`, `SessionCommand::ItemReady`, the five kinds, `BLOCKED_BY` and the app's `judge`, as they are on main (fact 1); it moves the loading of `item check`'s card into `check_in`, so that `item check` and this command share it, and changes no other code of item 154. It calls these of item 153: `HomeVars`, `data_folder`, `queue_for` with the list allowed, `home_folder` and `FoundQueue` (choice 2). It changes `find::queue_file`'s `Next:` lines for `item ready` only (choice 4); for `status`, `pending` and `wait` they stay byte for byte.

## Limits and open points for later items (not tested here)

- L1: one window stays: an editor that saves between the last read and the rename loses its save. Spec 05 and the spec-04 bullet say so. The command has no `--help` of its own.
- L2: on the list's fallback only, the search starts from the working folder, not from `<project>`: a call from a folder that is in no project of the file is refused, even when the file names `<project>` (case 5). On the installation queue the working folder does not matter (choice 3, case 12).
- L3: on the list's fallback, the reader's own codes come only when the file changes after the search; a listed file that is invalid before gives `queue_file_not_listed` with the reader's reason, and the `Next:` line of that refusal speaks of the list and the working folder, while the fix is in the file that its `Why` names. On the installation queue the reader's own refusal comes (choice 6).
- L4: a form that the cut does not handle, such as a `,` at the start of the line after the entry, is refused by the check in memory and the file keeps its bytes (case 6; item 152, L1). The person moves such an entry by hand.
- L5: until item A2, the printed `shipmaster start` names the installation file (choice 7), and running it adds that file to item 142's list, as `wait`'s printed `start` does today (item 153's follow-up). Item A2 drops the file and keeps the installation file out of the list.
- L6: a call that waits more than 10 s for the edit lock refuses with `queue_write_failed`. A crash between the create and the rename leaves `.<name>.shipmaster-<pid>.tmp` beside the queue file; no later call removes it (item 152, L4). For the installation queue that file is in `<data>/queue/`.
- L7: only the mode is kept: owner, group, extended attributes and ACLs of the old file are not copied (item 152, L5).
- L8: `queue_runs` says that a `shipmaster queue` holds the queue lock, not that it plans again; the second line names the two cases where it does not. `queue_runs` is a probe right after the write. A queue lock that cannot be probed counts as no queue.
- L9: the session guard cannot tell a person from a program that the person runs (ADR-013, section 3).
- L10: `shipmaster wait` still tells a person to `put "<project> <id>" in now in <file>` by hand (`wait.rs`, item 144). Changing it to the new command changes locked cases of item 144 in place; a later item does it.
- L11: the queue reader refuses every queue file on Windows, so `item ready` cannot run there; a native Windows build with no `SHIPMASTER_HOME` gets item 153's Windows refusal first.
- L12: a queue file whose path has a control character is shown without it: the texts, `args.file` and `next_command` then name a path that does not exist, while the document's `file` keeps the real one.
- L13: the `Next:` lines of `queue_file_not_listed` name `shipmaster queue import` and `shipmaster project add`, as ADR-018 decision 11 asks, before items C and B build them. Until then `shipmaster queue import` reads `import` as a queue file and `shipmaster project add` prints the usage line of `run` (fact 4); the same lines also name `shipmaster start <file>`, which works today.
- L14: `queue_file_changed` is not reached by a case: the window between the last read and the rename is too short to hit from a test. Item 152's case 7 tests `replace_file`'s `Changed`; this item maps it (read).
- L15: the gate ran on macOS only. CI's Linux job runs the cases; the installation cases set `SHIPMASTER_HOME`, so they do not depend on the platform's folder.
- L16: two texts are not tested here. A queue file that names no project, as an empty installation queue may, gives `queue_project_unknown` whose `Why:` line ends with `and it names` and no name. A `<file>.orq` that is not a folder, such as the tombstone of item C, gives `item_not_ready` with `item_started` and `its item lock cannot be read`, item 104's form for a lock it cannot read; item C gives that state its own refusal.
- L17: the check (choice 8) runs before the edit lock and is not run again under it. Under the lock the command reads the file again and checks that the project is still in it, but not the item's state: an item that starts between the check and the write, such as one that a `shipmaster queue` starts from an entry put in `now` by hand meanwhile, or a `shipmaster run` typed by hand, is not seen, and the entry moves all the same.

## Pre-RED gate

- Anchor: fe04cfe
- Result: passed
- Cases: 15
- Product lines: 451
- Adversarial check: e1f4789

The adversarial check: the review of 2026-12-22, by another session, read this item's unsplit contract and its gate on e1f4789 and found no blocking issue; it did not read the split (choice 19), which moves cases and code between this item and item 154 without changing them, nor the run on fe04cfe. The gate first ran stacked on a prototype of item 154's GREEN; it ran again on main at fe04cfe, once item 154 was merged, with the same cases, the same tests and the same interface, and the GREEN adapted to the real `judge` (fact 1). The anchor is fe04cfe.

## Expected size

15 cases: 14 new and 1 changed in place, which is a control. The cap is 24. At RED, 14 fail.

Product lines, measured against main at fe04cfe, without tests and docs: 451 added and 14 removed (fact 10), 613 at the factor 1.36, under the limit of 735 by 122. An overrun of 18%, as item 152's GREEN had, would give 532 added and 724 measured, still under the limit by 11; the limit is 540 added, 20% over this measure. The app has 379 (`item.rs` 330, `find.rs` 32, `json.rs` 17), the CLI 58 (`item.rs` 50, `argv.rs` 8) and the core 14 (`item_ready.rs` 8, `ready_mark.rs` 6). The RED has no stub. Tests: 921 lines in one new file, one line added in an older one, 13 lines of the golden file and one changed line of its README. Docs: about 20 changed lines in five files.

The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). This item is already the second part of a split (choice 19); if its GREEN still stops, the orchestrating session splits it again before a new RED, and states then where the golden file goes.

## For the desktop app

> New: `shipmaster item ready <project> <id> --json` prints `shipmaster-item-ready` v1: `file`, `project`, `item`, `from` (`next`, `later`, `now` or `null` for no list), `changed`, `position`, `queue_runs`, `next_command` and `text`. With an installation queue (`queue/queue.toml` in Shipmaster's data folder) it runs from any folder and `file` is that file; without one it uses the listed queue file of the working folder's project, so run it with the project's `path` from `shipmaster status` as the working folder. `next_command` is `shipmaster status` (no file for the installation queue, the file quoted for a listed one) when a queue holds the queue lock, else `shipmaster start <file>`, quoted, until item A2 drops the file for the installation queue. Offer it only when `item check` says `can_mark_ready: true`; the command runs the check again, with the queue's item locks, which `item check` does not read, and refuses with `item_not_ready` (`args.blocked_by`). A second call after an exit with no document is safe: an entry in `now` gives `changed: false`, or `item_not_ready` when its item has started since. Other refusals: `item_in_agent_session`, `installation_home_invalid` (`args.path`, as for `status`), `queue_file_not_listed` (no installation queue and no listed file fits), the queue reader's codes for the installation queue, `queue_project_unknown`, `item_file_missing`, `item_file_ambiguous`, `queue_write_failed` and `queue_file_changed` (run it again). These differ from the draft of 2026-12-21: the installation queue comes first, `installation_home_invalid` is new here, the `Next:` lines of `queue_file_not_listed` name `shipmaster queue import` and `shipmaster project add`, and `next_command` names no file for `status` on the installation queue.
