# Item 161: A person runs the installation queue without a path

Lane: behavior
Area: agent, answer, app, cli, core, json, pending, queue, refusal, run
Branch: item/161-run-the-installation-queue

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- `shipmaster queue [--once]`, `shipmaster start`, `shipmaster answer <id> <choice>` and `shipmaster close <project> <id>...`, given no file, read the installation queue, `<data>/queue/queue.toml`, found as item 153 finds it (ADR-018 decision 4, steps 1, 2 and 4). They never read the list of item 142. With no installation queue, or inside an agent session, they print their usage line, as today.
- `close` tells a file from a project by its first word: the file, unless that word is a project name by the queue reader's rule (decision 4).
- `shipmaster run <project> <item> --queue`, with no value, is a run with `--queue=<the installation file>`. With no installation queue it is refused with a new code, `installation_queue_missing`. `--queue=<file>` keeps its meaning, and `--queue=` stays a usage error.
- On the installation queue, `queue` and `start` never add the file to the list, and `start` starts `<shipmaster> queue` with no file.
- Every command that a command prints for the installation queue names no file: `start`'s `Next:` lines, `queue`'s lines, `item ready`'s `next_command`, `wait`'s `shipmaster start`, `pending`'s run command (a bare `--queue`) and its `shipmaster answer`, and `answer`'s refusals. A path under the queue's folder in an instruction is quoted (decision 4, last bullets).
- Agent sessions no longer get `SHIPMASTER_HOME`: the one exception to the kept prefix `SHIPMASTER_` (decision 8).
- No usage line, key, document version or golden file changes. For a typed file every text stays as it is, but `close` reads a first word that is a project name as the project, so a file named like one is typed `./<name>` (choice 4).

Order: ADR-018's item A2 (decision 11, row 5). It comes after item A1 (item 153) and item 106 (`item ready`), both on main since e1f4789 and f210f4f. Item F (the project's queue lock) comes next.

Status: draft by Claude, 2026-12-23. The pre-RED gate ran the same day in a scratch clone of main at 43a1e75 (release 0.52.0), on a branch of its own: this item's RED commit, d49c5f3, then its GREEN commit, e6da9b3, with every case as below. A review of the first gate added case 14 (no case could see the new code or its `args`, since `run` has no `--json`), tied case 2 to a line that only a plan after the re-read prints, added a session row to case 12 and reworded the README's queue-file sentence; the gate then ran again from 43a1e75, and the facts below are that run's. A mutation check then found two changes to the code that no case saw; rows were added to cases 7 and 17, and the RED and GREEN commits were made again from 43a1e75 with the same product code (fact 3). A second mutation check found two readings of `close`'s first word that case 7 did not tell from the reader's rule: one with no 40-character cap, and one that took a name with `-` for a file. Case 7 got a row for each, and the two commits were made again from 43a1e75 with the same product code. "Run" below means that gate, on macOS only, with real git and fakes of `gh`, `shipcraft`, `codex` and `claude` that record any call. "Read" means read in the code, not run. Every test and every probe ran with `SHIPMASTER_HOME` set to a scratch folder, and with `XDG_DATA_HOME`, `SHIPMASTER_SESSION` and `ORQ_SESSION` unset. The first run of the GREEN without the new tests found the five locked cases that this item changes in place (fact 1); ADR-018 named four of them, and not `run_queue.rs`'s usage case (choice 6).

- choice 1: ADR-018's open questions were answered by the owner on 2026-12-21, as recommended. This item opens three small ones, decided below by the owner's standing rule. Where the ADR leaves a detail open, the orchestrating session decided it below, under the owner's standing delegation for the orq items; a later item can change each one.
- choice 2: the order for `queue`, `start`, `answer` and `close` with no file: the usage rules first (the count of words, the flags, `answer`'s choice, `close`'s ids and its one id with `--pr`); then the agent session, which gives the usage line and reads nothing, also with a bad `SHIPMASTER_HOME`; then the data folder (item 153's `installation_home_invalid`); then `<data>/queue/queue.toml`, read by the queue reader as a typed file is; else the usage line. These commands never read the list (decision 4). The CLI calls item 153's `find::queue_for` with the list left out, as `watch` does.
- choice 3: `answer` takes `[<file>] <id> <choice>` and tells them apart by the number of words, as `wait` and `watch` do. `--note` is read from standard input only once the queue is found, so a usage line or a refusal never reads it.
- choice 4: `close`'s rule. The first word is the file unless it is a project name by the queue reader's rule, 1 to 40 of `a` to `z`, `0` to `9` and `-` (item 154's `is_project_name`, which the CLI reaches through `shipmaster_app::item`). A path with a `/` or a `.` is always a file; a file whose whole name is a project name is typed as `./<name>`. This changes the bytes of one form with no installation queue: `close p1 901 902 --from-report` read a file `p1` (a refusal, exit 1, when there is none, or inside an agent session the session refusal); now `p1` is the project and the command prints its usage line, exit 2. Cases 7 and 12 show it. ADR-018 decision 4 says that with no installation queue every command behaves byte for byte as today; its own rule for `close`, in the same decision, makes this one form the exception. Every row of the locked `close.rs` usage case still gets the usage line (fact 5).
- choice 5: a bare `run --queue`. The order: the usage rules (`--queue` at most once and not with `--queue=<file>`, `<item>` an item id); `--dry-run` reads no queue, as with `--queue=<file>` (item 026); then, outside an agent session, the data folder (`installation_home_invalid`) and the installation file (`installation_queue_missing`); then the run's own checks with `--queue=<that file>`, in their order. Inside an agent session nothing is resolved, and the run's session refusal comes first, as for `--queue=<file>`. The installation file reaches the run as its path; nothing else of the run changes.
- choice 6: the locked case `usage_rejects_empty_duplicate_and_non_id_queue_arguments_even_for_dry_run` (`run_queue.rs`, item 026) expects the usage line for a bare `--queue`. ADR-018 decision 4 gives that form a meaning, so its row `["--queue"]` changes in place: with the fixture's `SHIPMASTER_HOME`, which holds no installation queue, it gets the `installation_queue_missing` refusal. Its other rows do not change; its rows for an item that is not an id also run with a bare `--queue`, which still gives the usage line. ADR-018 did not list this case.
- choice 7: `start` on the installation queue starts `<shipmaster> queue` with no file, in `/`, with its environment, so the child finds the same installation queue, prints no file in its lines, and never adds it to the list. Its log's first line is `shipmaster start: starting <shipmaster> queue`.
- choice 8: the texts. On the installation queue only:
  - `start`: the `Next:` lines name `shipmaster status` and `shipmaster start` with no file, and quote `<file>.orq/queue.log` and `<file>.orq/logs/<project>-<id>.log`; its refusal quotes the log;
  - `queue`: its `done`, `waiting for item locks`, `stopped by` and `Next:` lines name `shipmaster status` with no file. The flag stays when the loop reads the file again at its 30 s tick;
  - `answer`: its refusals name `shipmaster pending` and `shipmaster pending --json` with no file, and quote `<file>.orq/answers.jsonl`;
  - `pending`: the run command of a rerun entry and of item 141's repair ends with a bare `--queue` and the file's flags; item 146's `next` names `shipmaster answer <id> test_wrong` and `test_right` with no file;
  - `wait`: `shipmaster start` with no file, in its `stopped` lines and its `nothing is known` refusal;
  - `item ready`: `next_command` is `shipmaster start` when no queue runs, and so is the command of its second line.
  The lines that say which file was read or changed keep it (`started shipmaster queue <file>`, `project <p> is not in queue file <file>`, `<id> is not a wait shipmaster pending lists for <file>`, `args.file`), and so do the children's `--queue=<file>` (decision 1).
- choice 9: `pending`'s run command is a value of the `shipmaster-pending` document (`command.argv` and `command.text`). It changes for the installation queue only; no key and no version changes, and the golden files hold a listed file, so none changes.
- choice 10: `SHIPMASTER_HOME` is left out of agent sessions by its exact name. Every other `SHIPMASTER_` variable is still kept, `SHIPMASTER_HOMEX` and `SHIPMASTER_HOME_OLD` included, so the locked `sessions_keep_shipmaster_and_orq_variables` keeps passing. The queue's children (`shipmaster run`) are not agent sessions; their environment does not change.
- choice 11: one new code, `installation_queue_missing`, at the end of `RefusalCode::ALL` (35 kinds). ADR-018 named it "roughly"; this item fixes it. Its `args` hold `path`, the installation file it looked for, when there is a data folder.
- choice 12: the item id is 161, the first free id after the plans; the orchestrating session gave it.

Decisions (each was open; this file does the recommended answer):
- (a) choice 2: a command with no file inside an agent session prints its usage line, as ADR-018 decision 4 says and as these commands do today for every form but `close`'s of choice 4, against the session refusal that the same command gives with a file. Decided 2026-12-23 by the owner's standing rule: the recommended answer, the usage line.
- (b) case 3: a typed path that happens to be the installation file is a typed file: its texts name it and `shipmaster queue` adds it to the list, against comparing it with the installation file, which would read the data folder for a typed file (decision 2). Decided 2026-12-23 by the owner's standing rule: the recommended answer, a typed file.
- (c) choice 7: `start` starts `queue` with no file, against `queue <file>` with a new flag that keeps the file out of the list. Decided 2026-12-23 by the owner's standing rule: the recommended answer, no file.

Sources: ADR-018 (decisions 1, 2, 4, 8 and 11, "JSON documents" and the Docs paragraph); items 026 (`run --queue`), 030 and 032 (`queue`), 069 and 145 (`answer`), 106 (`item ready`), 134 (`close`), 141 and 146 (`pending`'s commands), 142 (the list), 143 (`start`), 144 (`wait`), 153 (the data folder and its order) and 154 (`is_project_name`); `docs/specs/spec-04-cli.md` and `spec-05-queue-and-limits.md`.

## Discovery card

- Problem:
  - After item 153, a person reads the installation queue with no path, but must still type its path to start it, run it, answer it, close an item of it or run one of its items by hand. The commands that `pending`, `wait`, `start` and `item ready` print for it name the file, so a person copies a path that ADR-018 says nobody should type.
  - Agent sessions keep every `SHIPMASTER_` variable, so a session learns the data folder that a person or a test set.
- Success signal:
  - With `queue/queue.toml` in the data folder, `shipmaster start`, `shipmaster queue`, `shipmaster answer <id> <choice>`, `shipmaster close <project> <id>...` and `shipmaster run <project> <item> --queue` work from any folder, do what they do with the file typed, and the commands they print name no file.
  - The list of item 142 never gets the installation file.
  - With no installation queue, the four commands give their usage line as today, and `run --queue` is refused with `installation_queue_missing`. Inside an agent session nothing is read.
  - An agent session's environment has no `SHIPMASTER_HOME`.
- Out of this item:
  - the project's queue lock (item F), `queue import` (item C), `project add` and `project list` (item B);
  - the usage lines and `Next:` texts that show the file as optional (item E);
  - `pr.rs`'s placeholder `shipmaster close <queue file> <project> <id> --pr=<n>`, printed by a run that does not know the queue (L2).
- Process:
  - RED stubs: the constant `INSTALLATION_QUEUE_MISSING` in `refusal_code` (`crates/shipmaster-core/src/lib.rs`), after `QUEUE_WRITE_FAILED`, and no `RefusalCode` variant; `run_queue` in `crates/shipmaster-app/src/find.rs`, giving `Err(Refusal::new("shipmaster", "not built yet", "", ""))`. A stub's unused argument takes a leading `_`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: the GREEN without the new tests, the whole workspace (`cargo nextest run --workspace`): 1,940 tests, 1,935 passed and 5 failed: the five locked cases of "Locked cases", each on the line this item changes. That is how `run_queue.rs`'s case was found (choice 6).
2. Run: at the RED commit, d49c5f3, the whole workspace: 1,955 tests, 1,936 passed and 19 failed: the 19 cases of this item that fail at RED, each for the reason its row gives: cases 1, 3, 4, 5, 6, 8, 9, 10 and 17 on a usage line, exit 2, where another exit is expected; case 2 on no `waiting for item locks` line within 20 s, since `queue` printed its usage line; case 7 on `close p1q p1 901 --pr=7` reading the file `p1q`, exit 0; case 12 on `run --queue` giving its usage line where the session refusal is expected; case 13 on `command.argv` holding `--queue=<file>`; case 14 on the stub's code `refused`; case 15 on `SHIPMASTER_HOME` kept; case 16 on 34 kinds; cases 18 and 20 on `shipmaster start <quoted file>`; case 19 on the `run:` line. Case 11 passed (the control). `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. In the first gate, `close p1 901 902 --from-report` was among case 11's forms; on main that form reads a file `p1` (choice 4), so case 11 failed and was no control; the form became `close p1 901 --from-report`, and the three-word form went to cases 7 and 12. The rows added to cases 7 and 17 after the mutation check pass on main (a bare `--queue` gives `run`'s usage line, and `p_1` and the 41 a's are read as the file), except `close my-p1 p1 901 --pr=7`, which on main reads a file `my-p1` and is refused, exit 1; each case fails on an earlier row.
3. Run: at the GREEN commit, e6da9b3, the whole workspace passed: 1,955 tests, the 1,940 of the base and the 15 new cases (cases 16 to 20 changed in place). The test files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed. With the line that keeps the flag when the loop reads the file again taken out, case 2 failed: its second waiting line named the file. The line was put back. With `|| bare_queue.is_some()` taken out of `run`'s item id check, case 17 failed (`run <project> docs/items/item-901-readme-word.md --queue`, the first of the added rows, gave the `installation_queue_missing` refusal, exit 1, not the usage line); with `close`'s first word read by `is_item_id` in place of `is_project_name`, case 7 failed (`close p_1 p1 901 --pr=7` gave the usage line). With `is_project_name` replaced by a check of a-z, 0-9 and `-` with no length cap, case 7 failed (`close <41 a's> p1 901 --pr=7` gave the usage line); with it narrowed to names without `-`, case 7 failed (`close my-p1 p1 901 --pr=7` gave `queue file my-p1 cannot be read`, exit 1, not the usage line). Each change was put back.
4. Run: against main at 43a1e75, the RED and the GREEN together add 327 product lines and remove 96 (`git diff --numstat` over `crates/*/src`): the app 136 (`queue.rs` 70, `read.rs` 34, `find.rs` 30, `item.rs` 2), the CLI 99 (`main.rs` 57, `answer.rs` 25, `close.rs` 17), the core 78 (`pending.rs` 48, `queue_loop.rs` 23, `lib.rs` 5, `wait.rs` 2) and the agent adapter 14 (`children.rs` 9, `lib.rs` 5). The RED's stubs are 8 of the added lines. At the factor 1.36 that is 445 expected lines.
5. Read: the locked `the_other_commands_keep_a_typed_path` (`find_queue_file.rs`) runs `queue`, `queue --once`, `answer x hold`, `close p1 901 --pr=1` and `run . 901 --queue=` beside a list, with no installation queue: each still gets its usage line (run, at the GREEN). The locked `close.rs` usage case's rows that start with `missing` (a project name) still get the usage line: each breaks another usage rule (`--pr` with two ids, no flag, a bad id or flag) or, as `close missing p1 --from-report`, finds no installation queue.
6. Read: the locked `start_queue.rs` builds `Started::Started { file, pid, log }` and calls `queue::start` and `started_text`; `answer_note.rs` calls `read::answer_with_note`; `run_cancel.rs`, `rules.rs` and `run_checks_first.rs` build `RunRequest`. Those keep their signatures and fields; the GREEN adds siblings (Frozen interface).
7. Run: case 2 runs for about 32 s: after the first waiting line it holds a second item lock, which only the plan after the queue's 30 s tick, where the loop reads the file again, can show; it waits up to 60 s for that line, then stops the queue. `run --dry-run` calls `shipcraft` with or without `--queue` (case 9 removes that record); no other case calls a fake.

## Behavior

### The order (ADR-018 decision 4, for `queue`, `start`, `answer` and `close`)

1. A file typed on the command line: as today; the data folder is not read.
2. Else, inside an agent session: the usage line, exit 2, and nothing is read.
3. Else the data folder (item 153); then `<data>/queue/queue.toml` when `<data>`, `<data>/queue` and the file are there (item 153, choice 5). The command then does what it does with that file typed, but for the texts of choice 8, and `queue` and `start` never write the list.
4. Else the usage line, exit 2. The list of item 142 is never read.

### `run --queue`

As choice 5 says. With an installation queue, a bare `--queue` gives the run `--queue=<data>/queue/queue.toml`, the path item 153 finds (not canonicalized).

### The texts

As choice 8 says. For a typed or a listed file every text stays as it is.

### Docs (the GREEN's edits)

Only the sentences this item makes false:
- `docs/specs/spec-04-cli.md`, a new bullet after "With no file (items 142 and 153, ...)": "With no file (item 161): `shipmaster queue [--once]`, `shipmaster start`, `shipmaster answer <id> <choice>` (two words) and `shipmaster close <project> <id>...` read the installation queue as `shipmaster status` finds it, and never the list of item 142; with no installation queue, or inside an agent session, they print their usage line, exit 2, and read nothing. `close`'s first word is the file unless it is a project name by the queue reader's rule (1 to 40 of `a` to `z`, `0` to `9` and `-`); a file whose whole name is one is typed as `./<name>`. `shipmaster run <project> <item> --queue`, with no value, is `--queue=<the installation file>`; with no installation queue it is refused (`shipmaster refused: shipmaster run --queue finds no installation queue`, code `installation_queue_missing`, exit 1); inside an agent session the run's own refusal comes first; `--dry-run` reads no queue, as with `--queue=<file>`; `--queue` with `--queue=<file>`, or twice, is a usage error. On the installation queue, `shipmaster queue` and `shipmaster start` never add the file to the list, `start` starts `<shipmaster> queue` with no file, and every command these and `status`, `pending`, `wait` and `item ready` print for it names no file: `shipmaster start`, `shipmaster status`, `shipmaster pending`, `shipmaster answer <id> <choice>` and `shipmaster run <project> <item> --worktree --queue`; a path under `<file>.orq` in an instruction is quoted. Agent sessions do not get `SHIPMASTER_HOME`, the one `SHIPMASTER_` variable they do not keep."
- `docs/specs/spec-05-queue-and-limits.md`: the bullet "Session and runner slots are shared by every `shipmaster run` given `--queue=<file>`, whether the queue started it or a person did." ends with "A person's `--queue` with no value is the installation queue's file (item 161)."; in the bullet "A child given `--queue` takes the item's lock, ...", "A child given `--queue`" becomes "A child given `--queue` (or a person's run given `--queue` with no value, for the installation queue; item 161)".
- `README.md`:
  - the bullet of `--queue=<file>` ends with "`--queue` with no value takes those of the installation queue.";
  - "With no `<file>`, `status`, `pending`, `wait` and `watch` read the installation queue," becomes "With no `<file>`, `status`, `pending`, `wait`, `watch`, `queue`, `start`, `answer` and `close` read the installation queue,", and that bullet's last sentence becomes "Without it, inside a project of a listed queue file, `status`, `pending` and `wait` use that file, and the other commands need `<file>`. `close` takes its first word as `<file>` unless it is a project name; type `./<name>` for a file named like one.";
  - "Write the queue file outside every project and outside every `<project>.orq` folder, for example `~/queues/queue.toml`:" becomes "Write the queue file outside every project and outside every `<project>.orq` folder, for example `~/queues/queue.toml`. The installation queue, `queue/queue.toml` in Shipmaster's data folder, has the same form; the queue commands above read it when `<file>` is left out:". It does not tell a person to write the installation file by hand: item C's `queue import` puts a listed file there, and refuses an installation queue that already has a project (ADR-018 decision 5).

`spec-06` does not change: the state folder of the installation queue sits beside its file, which its line "Next to a queue file" already covers, and the list gets nothing new. The README's line on `shipmaster queue` adding the file to `~/.shipmaster/queues` and the usage lines change in item E (decision 4) and item C.

## Frozen interface

The command lines, texts, exits, codes and documents below are frozen. So are the Rust names that the tests call:

```rust
// shipmaster_core::refusal_code, after QUEUE_WRITE_FAILED
pub const INSTALLATION_QUEUE_MISSING: &str = "installation_queue_missing";
// shipmaster_core::RefusalCode gains InstallationQueueMissing, at the end of ALL (35 codes).

// shipmaster_app::find, beside item 153's data_folder; it reads no environment
pub fn run_queue(rule: DataRule, vars: &HomeVars) -> Result<PathBuf, Refusal>;
// Ok(<data>/queue/queue.toml) when item 153's installation_file finds it; else item 153's
// installation_home_invalid, or the installation_queue_missing refusals below.

// shipmaster_adapter_agent, unchanged signature (item 044)
pub fn session_keeps(agent: &str, name: &std::ffi::OsStr) -> bool; // false for SHIPMASTER_HOME
```

The command lines:

```text
shipmaster queue [<file>] [--once]
shipmaster start [<file>]
shipmaster answer [<file>] <id> <choice> [--note] [--json]
shipmaster close [<file>] <project> <id>... --from-report|--pr=<number>
shipmaster run <project> <item> [--worktree] --queue [<other flags>]
```

The usage lines do not change (item E changes them). `queue` and `start` take zero or one word, `answer` two or three, `close` a first word read by choice 4.

The new refusal, on stderr in three lines, exit 1 (`run` has no `--json`):

```text
shipmaster refused: shipmaster run --queue finds no installation queue
Why: --queue with no value names the installation queue, <data>/queue/queue.toml, and it does not exist
Next: give the queue file's path with --queue=<file>, or run the item without --queue

shipmaster refused: shipmaster run --queue finds no installation queue
Why: --queue with no value names the installation queue, and shipmaster has no data folder: SHIPMASTER_HOME is not set and HOME is not the path of a folder
Next: give the queue file's path with --queue=<file>, or run the item without --queue
```

`<data>` is the data folder as item 153 gives it, with a last `/`, `.` parts and `//` dropped and control characters dropped. The first has `args` `{"path": "<data>/queue/queue.toml"}`; the second `{}`. A bad `SHIPMASTER_HOME` or place gives item 153's `installation_home_invalid` refusals, byte for byte, for the four commands and for `run --queue`; under `answer --json` it is the `shipmaster-error` document with `command` `answer`.

The texts of choice 8, for the installation queue (`<quoted ...>` through `pending_shell_quote`; `<file>` is the installation file's canonical path for `start`, `queue`, `answer` and `pending`, and `<folder>` is `<file>.orq`):

```text
shipmaster start: started shipmaster queue <file>, pid <pid>, log <folder>/queue.log
Next: shipmaster status shows each item and why it waits

shipmaster start: a shipmaster queue already runs on <file>[ (pid <pid>, since <time>)]
Next: shipmaster status shows each item and why it waits; if one says can start for over 2 minutes, read <quoted folder/queue.log> and <quoted folder/logs/<project>-<id>.log>, if they exist, for why it did not start, and fix that; a queue starts an item only once, so run shipmaster start again once that queue has ended; if pid <pid> is still that shipmaster queue (ps -p <pid>), kill -INT <pid> stops it (its children keep running)
  (without a pid: ...so wait for that queue to end, then run shipmaster start again)

Next: read <quoted folder/queue.log>, fix the cause, then run shipmaster start again   (start's refusal)
shipmaster start: starting <shipmaster> queue                                          (the log's first line)

shipmaster queue: done: no child runs, no item lock is held, and nothing in Now can start that this shipmaster queue has not started already; shipmaster status says why the others wait
shipmaster queue: waiting for item locks: <project>/<id>[, ...]; shipmaster status shows their holders
shipmaster queue: stopped by <signal>; it starts nothing more and sends no signal to a child; children this shipmaster queue started still running: <n>; shipmaster status shows what still runs
Next: fix what the Why line says; shipmaster status shows what still runs; then run shipmaster queue again

Why: shipmaster pending lists no entry with this id now; an entry leaves the list when its wait ends, and a new journal row gives it a new id
Next: run shipmaster pending and answer an id it lists
Why: shipmaster pending --json lists in accepts what an entry takes, and this one does not list <choice> now
Next: do what its next line in shipmaster pending says
Next: fix what the Why line says (shipmaster keeps the answers of <file> in <quoted folder/answers.jsonl>), then run shipmaster answer again

<shipmaster> run <project path> <id> --worktree --queue [<the file's run flags>]   (pending's command.argv and run: line)
... then run shipmaster answer <quoted id> test_wrong, ... or shipmaster answer <quoted id> test_right, ...

Next: ... then run shipmaster start                                 (wait, item 153's texts with no file)
Next: check the id, or put "<project> <id>" in now in <file> and run shipmaster start

Next: no shipmaster queue runs on <file>; run shipmaster start to start it   (item ready; next_command "shipmaster start")
```

Every other part of each line is today's. The children of `queue` keep `--queue=<file>` (decision 1).

Documents: no key and no version changes. `shipmaster-answer` gives the installation file's canonical path in `file`, as `pending` does. `command.argv` and `command.text` of a `shipmaster-pending` entry hold a bare `--queue` for the installation queue (choice 9). No golden file changes; no new document.

Facts that keep the RED right:
- The names that exist only once the RED's stubs are there are `INSTALLATION_QUEUE_MISSING` and `find::run_queue`. Everything else is the GREEN's choice behind the command line (in the prototype: `RefusalCode::InstallationQueueMissing`; the app's `queue::prepare_at`, `start_at` and `started_text_at`, `read::answer_at` and `answer_with_note_at`; the core's `pending_answer_store_refusal_at`; `ChildProcesses::spawn_queue_of`). The locked tests call `queue::start`, `started_text`, `Started`, `read::answer_with_note` and `RunRequest` with today's arguments and fields (fact 6).
- The CLI cases build their fixture on `crates/shipmaster-cli/tests/fixtures/run_support.rs` as item 153's `installation_queue.rs` does (copied, since that file is locked): the data folder at `<root>/data home`, `SHIPMASTER_HOME` set on each command after `clean_command`, `PATH` the fake tools and the fixture's git. Fakes of `gh`, `codex`, `claude` and `shipcraft` record any call; no case may call them, but for the dry runs of case 9.
- Most cases compare the output with no file to the output of the same command with the file typed, and name the parts that differ (choice 8). Each command runs under a 40 s bound; case 2 runs about 32 s and kills its `queue` if it ends early (fact 7).
- A held item lock is the fixture's: `<folder>/items/p1-901.lock` with pid 4242, held by the case, so a run refuses before it calls a tool (cases 2, 8 and 13).
- Case 11 passes at RED: it is the control.

Unchanged: every command given a file, but `close` given a file whose whole name is a project name (choice 4); `status`, `pending`, `wait`, `watch`, `report`, `item check`, `item new` and `item ready` but for the texts of choice 8; the list of item 142 and its texts; every usage line; every key and document version; the queue reader and its rules; the children's `--queue=<file>`.

## Acceptance criteria (countable)

The cases are 1 to 20. Cases 1 to 15 are new; 16 to 20 are locked cases changed in place.

In `crates/shipmaster-cli/tests/installation_commands.rs` (new):

1. `start_starts_the_installation_queue_without_a_path`: an installation queue with an empty `now`: `start` from a folder outside every project prints the two lines with no file in `Next:`; the queue ends with its `done` line naming `shipmaster status` with no file in its log, whose first line is `shipmaster start: starting <shipmaster> queue`; the list is not made. The gap on main. Fails at RED: usage.
2. `queue_runs_the_installation_queue_and_start_names_no_file`: an entry whose item lock the case holds: `queue` prints `waiting for item locks: p1/901; shipmaster status shows their holders`; `start` gives the `already runs` text of the file typed with the three changes of choice 8; the case then holds `p1-902`'s lock too, and the plan after the file is read again prints a waiting line with `p1/902` and `shipmaster status` with no file; SIGTERM: exit 143 and the `stopped by` line with no file; no line names the file; the list is not made. Fails at RED: usage.
3. `the_installation_file_never_goes_in_the_list`: `queue --once` with no file prints the `done (--once)` line, takes the installation's `queue.lock` and makes no list; the same file typed prints the same and adds it to the list (decision (b)). Fails at RED.
4. `answer_answers_the_installation_queue_with_two_words`: `hold` and `retry --json` give the line in the installation's `answers.jsonl` and the output of the file typed (`file` the installation file); `retry --note` keeps the note. Fails at RED.
5. `answer_refusals_name_no_file`: an unknown id and a verdict an entry does not take: the refusals of the file typed with `shipmaster pending` named with no file, in text and JSON (`args.file` kept); an `answers.jsonl` that is a folder: the quoted path. Fails at RED.
6. `close_closes_on_the_installation_queue_when_the_first_word_is_a_project`: `close p1 901 --pr=7` from outside writes the row and prints the lines of the file typed; an unknown project: the refusal naming the installation file. Fails at RED.
7. `close_tells_a_file_from_a_project_name`: `q.toml` and `./p1q` are files; `P9` is a file (the reader's refusal); `p_1` is the file in the working folder, since `_` is not allowed in a project name: `close p_1 p1 901 --pr=7` exits 0; so is a name of 41 `a`s, since a project name has at most 40 characters: `close <41 a's> p1 901 --pr=7` exits 0; with no installation queue, `close p1q p1 901 --pr=7`, `close p1q p1 901 --from-report`, `close p1q 901 --pr=7`, `close p1 --pr=7` and `close my-p1 p1 901 --pr=7` (a name with `-` is a project name, so `p1` stands where an id goes) give the usage line, though a file `p1q` is there (choice 4); with one, `close p1q 901 --pr=7`: project `p1q` is not in it. Fails at RED: the file `p1q` is read.
8. `a_bare_queue_flag_reads_the_installation_queue`: with the item lock held, `run <project> 901 --worktree --queue` gives the bytes of `--queue=<file>`: the refusal that names pid 4242. Fails at RED: usage.
9. `a_bare_queue_flag_with_no_installation_queue_is_refused`: a missing data folder, an empty one, and `queue/` with only a state folder, with a listed file that fits: the refusal with its path; `SHIPMASTER_HOME` and `HOME` unset: the refusal with no data folder; `--queue --queue` and `--queue --queue=<file>`: usage; `--queue --dry-run`: the bytes of the dry run without it. Fails at RED.
10. `a_bad_shipmaster_home_refuses_the_commands_given_no_file`: `SHIPMASTER_HOME` empty and relative: the seven forms of the four commands and `run --queue` give `installation_home_invalid`, in text and JSON; `queue --once <file>` and `answer <file> ...` give the bytes they give with it unset. Fails at RED.
11. `with_no_installation_queue_the_commands_give_their_usage_as_today`: a missing data folder, an empty one, `queue/` with only a state folder, a listed file that fits, from outside and from the project: the seven forms give their usage lines; the list and the data folder do not change. Passes at RED (the control).
12. `inside_an_agent_session_no_command_reads_the_installation`: both markers, with a good and a relative `SHIPMASTER_HOME`: the seven forms and `close p1 901 902 --from-report` (on main, the session refusal: choice 4) give their usage lines; `run --queue` gives the run's session refusal, the bytes of `--queue=<file>`; the data folder does not change. Fails at RED: `run --queue` gives usage.
13. `pending_prints_a_run_command_that_reaches_the_installation_queue`: a refused item: `command.argv` is that of the file typed with a bare `--queue`; run as printed, with the item lock held, it gives the bytes of the typed command. Fails at RED.

In `crates/shipmaster-app/tests/run_queue_file.rs` (new):

14. `a_bare_queue_is_the_installation_file_or_installation_queue_missing`: `run_queue` for `MacOs` and `Xdg`: a missing data folder, given with and without a last `/`: the code `installation_queue_missing`, `by` `shipmaster`, the three lines and `args` `path`; no `SHIPMASTER_HOME` and no `HOME`: the second refusal and no `args`; with `queue/queue.toml` there: `Ok` of that path; a relative `SHIPMASTER_HOME`, and a `queue.toml` that is a folder: `installation_home_invalid`. Fails at RED: the stub's code `refused`.

In `crates/shipmaster-adapter-agent/tests/session_home.rs` (new):

15. `sessions_never_keep_shipmaster_home`: for `codex`, `claude`, another name and an empty one: `SHIPMASTER_HOME` dropped; `SHIPMASTER_SESSION`, `SHIPMASTER_HOMEX`, `SHIPMASTER_HOME_OLD`, `SHIPMASTER_X`, `ORQ_SESSION`, `HOME` and `XDG_CONFIG_HOME` kept, and `ORQ_HOMEX` with a NUL byte by its prefix, as today; `XDG_DATA_HOME` and `shipmaster_home` dropped. Fails at RED.

Changed in place:

16. `crates/shipmaster-core/tests/refusal_kinds.rs`, `every_kind_has_its_frozen_name`: `installation_queue_missing` after `queue_write_failed`, and 35 kinds. Fails at RED: 34.
17. `crates/shipmaster-cli/tests/run_queue.rs`, `usage_rejects_empty_duplicate_and_non_id_queue_arguments_even_for_dry_run`: the row `["--queue"]` leaves the usage rows and gets the `installation_queue_missing` refusal with the fixture's `<root>/shipmaster-home/queue/queue.toml` (choice 6); an item that is not an id (`docs/items/item-901-readme-word.md`, `901.md`, `Abc`, `_1`, 41 ones) with `--queue` or `--queue --dry-run` still gives the usage line, as with `--queue=<file>`. Fails at RED: usage.
18. `crates/shipmaster-cli/tests/installation_queue.rs`, `wait_prints_its_commands_without_the_file` (item 153, case 16): the two expected lines of the installation queue end with `run shipmaster start` and say `run shipmaster start (<quoted log> says why ...)`, with no file. Fails at RED.
19. The same file, `status_and_pending_print_their_own_commands_without_the_file` (item 153, case 18): the `run:` line of `pending` and `command.argv` hold a bare `--queue`; `pending --json` is the document of the file typed with that flag and the last line changed, in place of the same bytes. Fails at RED.
20. `crates/shipmaster-cli/tests/item_ready.rs`, `the_installation_queue_comes_first_from_any_folder` (item 106, case 12), through its helpers `next` and `moved`, which only this case calls with `installed` true when no queue runs: `run shipmaster start to start it` and `next_command` `shipmaster start`. Fails at RED.

### Locked cases

The gate ran the whole workspace at the RED and at the GREEN (facts 2 and 3); only cases 16 to 20 of the older files changed, in place. Near this item, and as they are: `find_queue_file.rs` (all 11 cases, among them `the_other_commands_keep_a_typed_path`, fact 5), `queue_start.rs`, `queue_relative_path.rs`, `close.rs`, `answer*.rs`, `run_queue.rs`' other cases, `installation_queue.rs`' other cases, `item_ready.rs`' other cases, `wait.rs`, `pending*.rs`, `program_name.rs`, `json_names.rs`, `json_errors.rs`, `json_snapshots.rs` and `session_guard_names.rs` of the CLI; `start_queue.rs`, `run_cancel.rs`, `rules.rs` and `data_folder.rs` of the app; `wait.rs` and `refusal_kinds.rs`' other cases of the core; `session_marker_names.rs` (`sessions_keep_shipmaster_and_orq_variables`) and `session_cuts.rs` of the agent adapter; the arch tests (`home_variables.rs`, `app_surface.rs`, `entry_layer.rs`, `refusal_kinds.rs`).

| Boundary | Cases |
|---|---|
| `start` and `queue` with no file, and the list | 1, 2, 3 |
| `answer` with two words, and its refusals | 4, 5 |
| `close`'s first word | 6, 7 |
| A bare `run --queue`, with and without an installation queue | 8, 9, 14, 17 |
| A bad `SHIPMASTER_HOME` | 10 |
| No installation queue: as today | 11 |
| Inside a session | 12 |
| The printed commands with no file | 2, 5, 13, 18, 19, 20 |
| `SHIPMASTER_HOME` out of sessions | 15 |
| The new code and its `args` | 14, 16 |

## Limits and open points for later items (not tested here)

- L1: five texts of choice 8 are not tested: `start`'s refusal (its child ended or did not take the lock), `queue`'s `Next:` line after a refusal, item 141's repair command, item 146's `shipmaster answer` text and `wait`'s `nothing is known` refusal. Each is made by the same rule as the tested ones (read in the code).
- L2: `pr.rs` prints `shipmaster close <queue file> <project> <id> --pr=<n>` as a placeholder; a run does not know whether its queue is the installation's. Item E can make it `shipmaster close <project> <id> --pr=<n>` once `close` with no file is the usual form.
- L3: between `start`'s check and its child's own read, a person could remove or replace `queue.toml`; the child then refuses in its log, and `start` reports that it ended (choice 7).
- L4: a data folder whose path is not UTF-8 reaches `run` through `--queue` as text with replacement characters, which names no file, so the queue reader refuses it. Every other command reads it as it is.
- L5: until item F, a queue of a typed file and the installation queue can plan one project together (ADR-018 decision 6).
- L6: `SHIPMASTER_HOME` is left out of agent sessions only (choice 10). `shipcraft pr` runs with the run's own environment, so a review session that `shipcraft` starts may still get it; not checked here.
- L7: until item E, the usage lines still show `<file>`, and `queue`'s line on the list in the README stays.
- L8: the gate ran on macOS only; no case branches on the OS, since each sets `SHIPMASTER_HOME` (case 9's row without `SHIPMASTER_HOME` and `HOME` has no data folder on any OS).

## Pre-RED gate

- Anchor: 43a1e75
- Result: passed
- Cases: 20
- Product lines: 327
- Adversarial check: 43a1e75

Another session fills the adversarial check line, as ADR-013 says; the session that wrote this file does not.

On 43a1e75, the RED commit failed 19 of the 20 cases, each for the reason its row gives, and the control passed (fact 2); the GREEN passed all 20 and the whole workspace, 1,955 of 1,955 (fact 3).

## Expected size

20 cases: 15 new and 5 changed in place; 1 of the new ones is a control. The cap is 24. At RED, 19 fail.

Product lines, measured against main at 43a1e75, without tests and docs: 327 added and 96 removed (fact 4), 445 at the factor 1.36. Tests: 982 lines in three new files (874, 80 and 28), and 51 added and 17 removed lines in four older files. Docs: 6 changed lines in three files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the texts become an item of their own, to land after this one: this item keeps the order, the bare `--queue`, the code, the list rule and the session rule (cases 1, 3, 4 and 6 to 17 without their text checks), and the next one changes the texts of choice 8 (cases 2, 5, 13, 18, 19 and 20).

## For the desktop app

> Nothing changes for the app while it passes a file by its absolute path. With an installation queue (`queue/queue.toml` in Shipmaster's data folder), the app may call `shipmaster start`, `shipmaster answer <id> <choice> [--note] --json` and `shipmaster close <project> <id>... --pr=<n>` with no file; `shipmaster-answer`'s `file` is the installation file, as `pending`'s is. A `shipmaster-pending` entry's `command.argv` for the installation queue ends with a bare `--queue`, which runs as printed. Without an installation queue these commands give their usage line, exit 2, as today. The app keeps its path field until item C (ADR-018 decision 11).
