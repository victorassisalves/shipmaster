# Item 153: A person reads the installation queue without a path

Lane: behavior
Area: app, arch, cli, core, platform, queue, refusal
Branch: item/153-read-the-installation-queue

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- Shipmaster gets a data folder (ADR-018 decision 2): `SHIPMASTER_HOME` when it is set, else the platform's folder: `$HOME/Library/Application Support/Shipmaster` on macOS, `$XDG_DATA_HOME/shipmaster` (when that is an absolute path) or `$HOME/.local/share/shipmaster` on Linux. With no `SHIPMASTER_HOME` and no usable `HOME` there is no installation. A `SHIPMASTER_HOME` that is not an absolute path is refused, never ignored.
- `status`, `pending`, `wait` and `watch` given no file read the installation queue, `<data>/queue/queue.toml`, when it exists (ADR-018 decision 4). Else `status`, `pending` and `wait` keep the search of item 142, and `watch` keeps its usage line. `watch` takes `[<file>] <project> <id>`, as `wait` does.
- Their own texts name no file for the installation queue: a printed `shipmaster status`, `pending`, `wait` or `watch` command has no file, and a path under the queue's folder in an instruction is quoted.
- One new refusal code, `installation_home_invalid`: for `SHIPMASTER_HOME`, and for a data folder, `queue` folder or `queue.toml` that is a link or not of its kind.
- Two architecture tests (ADR-018 decision 9): every CLI test file that runs the binary sets `SHIPMASTER_HOME`, and only `shipmaster-cli/src` reads `SHIPMASTER_HOME`, `XDG_DATA_HOME` and `HOME`.
- Nothing writes the data folder. No command, key, document version or usage line changes for a person who types a file, or who has no installation queue.

Order: ADR-018's item A1 (decision 11, row 3). It comes after the mechanical change of decision 9 (every test that runs the binary sets `SHIPMASTER_HOME` and removes `XDG_DATA_HOME`), which is on main (25b8892). Item 106 (`item ready`) comes next, adapted as decision 11 says.

Status: draft by Claude, 2026-12-21. The pre-RED gate ran the same day in a scratch clone of main at e0a84f5 with the mechanical change of decision 9 on top, as its branch held it before the squash merge; main at 25b8892 has the same tree: this item's RED, then its GREEN, with every case as below. "Run" below means that gate, on macOS only, with real git and fakes of `gh`, `shipcraft` and the agents, which no case calls. "Read" means read in the code, not run. The built program was driven with `SHIPMASTER_HOME` set to scratch folders and with a scratch `HOME` (facts 5 to 8). The gate's first RED commit had three contract bugs in its own tests, which the GREEN found; they were corrected in the RED commit before the GREEN commit: a refusal's `args` keep a value on one line and trimmed (`Refusal::with_arg`), so case 3's row with a leading space became `data /x`; case 18 checks the file kept by `run --queue=`, the command `pending` prints for its entry, not by `answer`; one usage row of case 12 has `--json`. Case 16 gained its fourth part before the RED commit was made again. The review of 2026-12-22 found one bug, which it corrected in the RED and the GREEN: a data folder given with a last `/`, `/.` or `//` (for example `SHIPMASTER_HOME=<link>/`) made the system follow a link in place of the data folder, so the queue was read through it; choice 5 now drops those parts before the check, and case 14 tests them.
- choice 1: ADR-018's open questions (a) and (b) were answered by the owner on 2026-12-21, as recommended: the platform's data folder with `SHIPMASTER_HOME` over it, and the file argument kept as an optional override. This item opens no new question. Where the ADR leaves a detail open, the orchestrating session decided it below, under the owner's standing delegation for the orq items; a later item can change each one.
- choice 2: the platform crate holds `DataRule` and `data_rule()`, the one place with an OS `cfg` (arch test `os_specific.rs`). The app holds `data_folder(rule, vars)` beside item 142's `home_folder`, and takes the rule and the three variables as arguments, so every rule runs on any host and in-process tests never read the real environment. Only the CLI entry reads the variables (decision 2; case 7).
- choice 3: a variable is set when it is in the environment, also when it is empty. `SHIPMASTER_HOME` is used as it is given: not canonicalized, a last `/` kept, and it need not exist. A missing folder has no `queue/queue.toml`, so the command goes on to step 3 of decision 4, as decision 9 says for the test fixtures. `XDG_DATA_HOME` counts on Linux only when it is an absolute path; it need not exist either. On macOS it never counts.
- choice 4: a native Windows build refuses whenever `SHIPMASTER_HOME` is not set, with or without `HOME`, with the text of every other OS-specific refusal (`not supported on Windows yet; use WSL`). The platform folder of Windows waits for ADR-011 stage 2, and the queue reader refuses every queue file there anyway (item 152, L7).
- choice 5: "exists" (decision 4, step 2) is read without following links, for each of `<data>`, `<data>/queue` and `<data>/queue/queue.toml`, in that order. Missing: no installation queue, and the command goes on to step 3. A link: refused, as decision 2 refuses a link in place of the data folder. Reads follow the same rule as writes will, so a read and a later `project add` or `queue import` agree on the place, and the state folder `queue.toml.orq` stays beside the file in the data folder, where decision 1's one rename needs it. A folder that is not a folder, or a `queue.toml` that is not a regular file (a folder, a fifo that would block the reader), is refused; so is a path whose kind cannot be read. A refusal never falls back to the list: the person sees why the installation cannot be used. A link above the data folder (in a parent folder) is followed, as in any path. Before the check, the data folder's path drops a last `/` and every `.` part, and joins a `//` into one (`Path::components`, without reading the disk), since the system follows a link named with a last `/` or `/.`; `data_folder` still gives the value as it is given (case 2).
- choice 6: one code, `installation_home_invalid`, for both the variable and the place. Both mean that the person must fix where the installation lives; the What line tells them apart. ADR-018 named the code "roughly"; this item fixes it. Its `args` hold `path`: the value of `SHIPMASTER_HOME`, or the path the Why line names.
- choice 7: a `queue.toml` that is there but that the queue reader refuses gets the reader's own refusal, byte for byte as for the same file typed, and the list is not read.
- choice 8: the order of the checks: the usage rules first (word count, flags, the id of `wait` and `watch`, `--follow` with `--json`); then the agent session, which gives the usage line and reads nothing, also with a bad `SHIPMASTER_HOME`; then the data folder; then the file. A command given a file never resolves the data folder (decision 2), so a bad `SHIPMASTER_HOME` changes nothing for it, nor for `report`, `item check`, `item new` or `run`.
- choice 9: `watch` with two words, `<project>` and `<id>`, reads the installation queue, and prints its usage line when there is none: it never reads the list (decision 4). With three words nothing changes. Its usage line keeps `<file>` until item E (decision 4).
- choice 10: decision 4 says each item that lets a command reach the installation queue drops the file from its own texts. Here a printed command drops its file only when that command reaches the installation queue in this item: `status`, `pending`, `wait` and `watch`. `start`, `queue`, `answer`, `close` and `run --queue=<file>` keep the file, quoted as today, until item A2, since without a file they would print their usage line. The texts that change, for the installation queue only:
  - `status`: `unlisted: <n> done; shipmaster status --json lists them`;
  - `pending`: the last line, `pending: ...; shipmaster status shows the rest`, and the `status` command of an entry whose reason `pending` does not know;
  - `wait`: `shipmaster pending`, `shipmaster status` and `shipmaster wait <project> <id> --after-merge` with no file; the queue log, the item's log and the queue lock's folder quoted;
  - `watch`: `more: shipmaster watch <project> <id> --after=<n>`, and the events folder quoted in the Next line of `events_unreadable`.
  The lines that say which file was read (`shipmaster status of <file>`, `shipmaster pending of <file>`, a What line that names the file) keep it. The paths that `pending` shows as evidence (a log, the journal) are data and do not change.
- choice 11: `wait` treats the installation queue as a file it did not type: its command to run again names no file, as with the list of item 142.
- choice 12: the two architecture tests read text in the test files themselves, so they add no product line. The first follows `#[path = "..."]` and `include!("...")` to the end, skips `//` lines (the fixture `me.rs` names `CARGO_BIN_EXE_` in a comment), and checks that the files that run the binary are at least 100; a scratch folder checks the check. The second matches `var("<name>")` and `var_os("<name>")` with the literal name, so a list of names that sessions keep (the agent adapter's `"HOME"`) and a call with a variable (`rules.rs`) do not count; it also checks that the CLI reads each of the three. Both read `crates/` from the repository root.
- choice 13: the item id is 153, the first free id after the plans; the orchestrating session gave it.

Sources: ADR-018 (decisions 1, 2, 4, 8, 9 and 11, "JSON documents", the open questions); ADR-011 (stage 2, the WSL refusal); ADR-012 (the app layer); items 117 (`watch`), 142 (the list and its search), 144 (`wait`) and 152 (the form of this file); `docs/specs/spec-04-cli.md`, `spec-05-queue-and-limits.md` and `spec-06-environment-contract.md`.

## Discovery card

- Problem:
  - Every command that reads a queue needs the queue file's path, or a list of paths in the home folder that `shipmaster queue` wrote (item 142). The owner asked for one queue per installation, which no command and no screen asks a path for (ADR-018).
  - Tests run the binary with the person's environment around it; once a command reads a data folder, a test that forgets `SHIPMASTER_HOME` could read the real one.
- Success signal:
  - With `queue/queue.toml` in the data folder, `shipmaster status`, `pending`, `wait <project> <id>` and `watch <project> <id>` read it from any folder, give the same document as with the file typed, and print no file in the commands they print.
  - With no installation queue, every command behaves as today, byte for byte. A bad `SHIPMASTER_HOME` is refused with `installation_home_invalid` and never falls back to the list; a typed file never reads it; inside an agent session nothing is read.
  - The two architecture tests pass, and fail when a test file runs the binary without `SHIPMASTER_HOME` or a crate other than the CLI reads one of the three variables (fact 9).
- Out of this item:
  - any write to the data folder, `project add` and `queue import` (items B and C);
  - the installation queue in `queue`, `start`, `answer` and `close`, a bare `run --queue`, and `SHIPMASTER_HOME` left out of agent sessions (item A2);
  - the project's queue lock (item F);
  - the usage lines that show the file as optional (item E);
  - `item ready` (item 106, after this item).
- Process:
  - RED stubs: the constant `INSTALLATION_HOME_INVALID` in `refusal_code` (`crates/shipmaster-core/src/lib.rs`), after `ITEM_WRITE_FAILED`, and no `RefusalCode` variant; `DataRule` and `data_rule()` in `crates/shipmaster-platform/src/lib.rs`, with `data_rule()` giving `DataRule::Xdg`; `HomeVars` and `data_folder` in `crates/shipmaster-app/src/find.rs`, with `data_folder` giving `Err(Refusal::new("shipmaster", "not built yet", "", ""))`. A stub's unused argument takes a leading `_`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: at the RED commit, the whole workspace had 1,876 passes and 14 failures, the 14 cases that fail at RED below, each on its first assertion: case 1 on 28 kinds where 29 are expected; cases 2, 4 and 5 on `Err("not built yet")` where `Ok` is expected, case 3 on the code `refused` where `installation_home_invalid` is expected; case 7 on the CLI reading `HOME` only; cases 8, 11, 17 and 18 on the usage line, exit 2, where 0 is expected; case 9 on `status --json` naming the listed file where the installation file is expected; cases 12 and 14 on exit 0 from the listed file where the refusal, exit 1, is expected; case 16 on the usage line where exit 10 is expected. Cases 6, 10, 13 and 15 pass (controls). `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. The whole workspace ran on the first RED commit; the corrections of the status line changed three rows and added a part to case 16, and the four test files ran again on the corrected RED commit with the same 14 failures and 4 passes.
2. Run: at the GREEN commit, the whole workspace passed: 1,890 tests, the 1,873 of the base and the 17 new cases (case 1 changed in place). The test files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed.
3. Run: against main at 25b8892 (the gate's base, the same tree), the RED and the GREEN together add 364 product lines and remove 49 (`git diff --numstat` over `crates/*/src`), the 3 lines of the review's correction included: the app 218 (`find.rs` 143, `watch.rs` 43, `read.rs` 22, `wait.rs` 10), the core 69 (`pending.rs` 17, `status.rs` 14, `queue_source.rs` 12, `wait.rs` 21, `lib.rs` 5), the CLI 53 (`main.rs` 26, `watch.rs` 22, `pending.rs` 5) and the platform 24. The RED's stubs are 36 of the added lines. At the factor 1.36 that is 495 expected lines.
4. Read: decision 9's mechanical change sets `SHIPMASTER_HOME` to a folder of each case's scratch root that is never made (`run_support.rs`, `write_set.rs` and six test files). That folder has no `queue/queue.toml`, so every older test reaches step 3 as before (fact 2). The locked `the_other_commands_keep_a_typed_path` (`find_queue_file.rs`) runs `watch p1 901` and expects the usage line: it still gets it, since its fixture has no installation queue.
5. Run, by the built program, with `SHIPMASTER_HOME` set to a scratch folder `data home` holding `queue/queue.toml`, from a folder outside every project: `status` and `pending`, text and JSON, read it, and `file` is its canonical path; `wait p1 901` on an item that ended `refused` printed `Next: shipmaster pending shows the evidence and what to do`, and `shipmaster pending`, run as that line says from the same folder, printed the pending of the installation queue; `pending`'s last line was `pending: 1 waiting for a person; shipmaster status shows the rest`, and its `run` command kept `'--queue=<file>'`. After the four commands the data folder held only `queue/queue.toml`: no `queue.toml.orq` was made.
6. Run, by the built program: `SHIPMASTER_HOME` empty, `relative` and `./x`: `installation_home_invalid` in text (`status`, `wait`) and JSON (`watch`), exit 1; the same with a typed file: the status of that file, exit 0. An empty folder: the usage lines of `status` and `watch`, exit 2. A file: `... afile is not a folder`. A link to the data folder: `... alink is a symlink`. `HOME` removed and no `SHIPMASTER_HOME`: usage. `SHIPMASTER_SESSION=1`: usage.
7. Run, by the built program, with a scratch `HOME` and no `SHIPMASTER_HOME`: a queue in `$HOME/Library/Application Support/Shipmaster/queue/queue.toml` was read, and `XDG_DATA_HOME` set to a folder with another queue did not count on macOS. The real data folder of the machine was not made by the gate: it did not exist before or after.
8. Run, by the built program: `watch p1 901 --limit=2` printed `more: shipmaster watch p1 901 --after=2`, and that command, run as printed, printed the third event; `--follow` printed the three events and ended, since no run held the item lock. With the file typed, the `more` line names the file, as before.
9. Run: with the line that sets `SHIPMASTER_HOME` taken out of `short_flags.rs`, case 6 fails and names that file; with `std::env::var_os("XDG_DATA_HOME")` added to an app source, case 7 fails and names that line. Both were put back.
10. Run, by the built program: `watch p1 901`, text and JSON, and `wait p1 901 --timeout=1` on an installation queue with no `queue.toml.orq` printed `no events` and their wait, and made no folder: the data folder held only `queue/queue.toml` after them. No fake tool was called in facts 5 to 10.

## Behavior

### The data folder

`data_folder(rule, vars)`, in this order (ADR-018 decision 2):
1. `SHIPMASTER_HOME` set: an absolute path is the data folder, as given; any other value, empty included, is refused.
2. Else `DataRule::Windows`: refused (choice 4).
3. Else no usable `HOME` (an absolute path of an existing folder, item 142's rule): `Ok(None)`, whatever `XDG_DATA_HOME` says.
4. Else `MacOs`: `$HOME/Library/Application Support/Shipmaster`; `Xdg`: `$XDG_DATA_HOME/shipmaster` when that is an absolute path, else `$HOME/.local/share/shipmaster`.

### The order (ADR-018 decision 4, for `status`, `pending`, `wait` and `watch`)

1. A file typed on the command line: as today; nothing above is read.
2. Else, inside an agent session: the usage line, and nothing is read.
3. Else the data folder; then `<data>/queue/queue.toml` when `<data>`, `<data>/queue` and the file are there (choice 5). Then the queue reader reads it as it reads a typed file.
4. Else, for `status`, `pending` and `wait`, the search of item 142, as today; for `watch`, the usage line.

### The texts

As choice 10 says. For a typed or a listed file every text stays as it is.

### Docs (the GREEN's edits)

Only the sentences this item makes false:
- `docs/specs/spec-04-cli.md`:
  - the bullet of `shipmaster watch` ends with: "With two words, `<project>` and `<id>`, it reads the installation queue as `shipmaster status` finds it (item 153), and prints its usage line when there is none; it never reads the list of item 142."
  - the bullet "With no file (item 142, ...)" starts: "With no file (items 142 and 153, `shipmaster pending`, `shipmaster wait` and `shipmaster watch` too): inside an agent session, the usage line, exit 2, and nothing is read. Otherwise the installation queue, `<data>/queue/queue.toml`, when it exists, `<data>` being Shipmaster's data folder: `SHIPMASTER_HOME` when it is set; else `$HOME/Library/Application Support/Shipmaster` on macOS, and `$XDG_DATA_HOME/shipmaster` when that is an absolute path, else `$HOME/.local/share/shipmaster`, on Linux; with neither `SHIPMASTER_HOME` nor a usable `HOME` there is none. A `SHIPMASTER_HOME` that is not an absolute path (`shipmaster refused: SHIPMASTER_HOME is "<value>", not an absolute path`), or a data folder, `queue` folder or `queue.toml` that is a link or not of its kind (`shipmaster refused: the installation queue <file> cannot be used`), is refused with code `installation_home_invalid`, exit 1, and the list is not read. A command given a file never reads these variables. With no installation queue, the list of item 142, for `status`, `pending` and `wait` only: with no home folder (`HOME` not an absolute path of a folder), no list or an empty one, the usage line, exit 2." The rest of the bullet stays.
- `docs/specs/spec-05-queue-and-limits.md`: after "shipmaster gives no session its path." in "The queue file": "The installation queue (item 153) is such a file at a fixed place, `queue/queue.toml` in Shipmaster's data folder, so a session can work out its path; inside an agent session, a command given no file never reads it."; in the bullet of item 142, "with no file read it" becomes "with no file and no installation queue (item 153) read it".
- `README.md`: the line "With no `<file>`, inside a project of a listed queue file, ..." becomes: "With no `<file>`, `status`, `pending`, `wait` and `watch` read the installation queue, `queue/queue.toml` in Shipmaster's data folder, when it exists: `SHIPMASTER_HOME`, else `~/Library/Application Support/Shipmaster` on macOS or `$XDG_DATA_HOME/shipmaster` (else `~/.local/share/shipmaster`) on Linux. Without it, inside a project of a listed queue file, `status`, `pending` and `wait` use that file."

`spec-06` does not change: nothing is written, and its line on the home folder names item 142's list only. ADR-018 decision 11 puts README lines 57 to 65 and 82 in items A2 and C.

## Frozen interface

The command lines, texts, exits, codes and documents below are frozen. So are the Rust names that the tests call:

```rust
// shipmaster_core::refusal_code, after ITEM_WRITE_FAILED
pub const INSTALLATION_HOME_INVALID: &str = "installation_home_invalid";
// shipmaster_core::RefusalCode gains InstallationHomeInvalid, at the end of ALL (29 codes).

// shipmaster_platform (lib.rs)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRule { MacOs, Xdg, Windows }
pub fn data_rule() -> DataRule; // MacOs on macOS, Xdg on other Unix, Windows elsewhere

// shipmaster_app::find
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeVars {
    pub shipmaster_home: Option<OsString>,
    pub home: Option<OsString>,
    pub xdg_data_home: Option<OsString>,
}
pub fn data_folder(rule: DataRule, vars: &HomeVars) -> Result<Option<PathBuf>, Refusal>;
```

The command lines do not change: the usage lines of `status`, `pending`, `wait` and `watch` stay byte for byte (item E changes them). `watch` now takes two or three words before its flags.

The refusals, on stderr in three lines, exit 1; under `--json` (`status`, `pending`, `watch`) the `shipmaster-error` document on stdout with `command` the command, `by` `shipmaster`, `code` `installation_home_invalid` and `args` `{"path"}`. `wait` has no `--json`.

```text
shipmaster refused: SHIPMASTER_HOME is "<value>", not an absolute path
Why: shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong
Next: set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line

shipmaster refused: the installation queue <data>/queue/queue.toml cannot be used
Why: <path> is a symlink | <path> is not a folder | <path> is not a regular file | cannot read <path>: <the operating system's words>
Next: fix what the Why line says, or set SHIPMASTER_HOME to another folder; or give the queue file's path on the command line

shipmaster refused: shipmaster has no data folder on this system
Why: not supported on Windows yet; use WSL
Next: run shipmaster in WSL, or set SHIPMASTER_HOME to an absolute path; or give the queue file's path on the command line
```

`<value>` is `SHIPMASTER_HOME` with its control characters dropped (but tab) and, when it is not UTF-8, its bytes read as UTF-8 with replacement characters; `args.path` is that value on one line, trimmed, as every refusal's `args` are. `<data>` is the data folder as found, not canonicalized, with a last `/`, `.` parts and `//` dropped as choice 5 says; `<path>` is `<data>`, `<data>/queue` or `<data>/queue/queue.toml`, the first that fails, in that order, and `args.path` is the same. `is not a folder` is for `<data>` and `<data>/queue`; `is not a regular file` for `queue.toml`. The Windows refusal has `args` `{}`; it is reached only through `data_folder` on a native Windows build (case 4).

The texts of choice 10, for the installation queue (`<quoted ...>` through `pending_shell_quote`, as `PendingCommand` quotes):

```text
unlisted: <n> done; shipmaster status --json lists them
pending: <n> waiting for a person; shipmaster status shows the rest
pending: <n> waiting for a person, <h> held by an answer; shipmaster status shows the rest
Next: shipmaster pending shows the evidence and what to do
Next: ... then run shipmaster wait <project> <id> --after-merge[ --timeout=<minutes>]
Next: read <quoted folder/queue.log> and <quoted folder/logs/<project>-<id>.log>, if they exist, ...; then run shipmaster start <quoted file>
Next: shipmaster status shows what is in progress; if that can start, run shipmaster start <quoted file> (<quoted folder/queue.log> says why when it does not); ...
Next: fix what the Why line says (shipmaster keeps its queue lock in <quoted folder>), then run shipmaster wait again
more: shipmaster watch <project> <id> --after=<n>
Next: check <quoted folder/events/<project>-<id>>: shipmaster writes it during a --queue run and never follows a link there
```

`<file>` is the installation file's canonical path and `<folder>` is `<file>.orq`. Every other part of each line is today's.

Documents: no key changes and no version changes (ADR-018, "JSON documents"). `shipmaster-status` and `shipmaster-pending` give the installation file's canonical path in `file`. A value that holds a printed `status` command (the `command` of a `pending` entry whose reason it does not know) names no file for the installation queue. No golden file changes; no new document.

Facts that keep the RED right:
- Names that exist only once the RED's stubs are there: `INSTALLATION_HOME_INVALID`, `DataRule`, `data_rule`, `HomeVars` and `data_folder`. Everything else is the GREEN's choice behind the command line (in the prototype: `RefusalCode::InstallationHomeInvalid`; `QueueSpec::at_installation` and `installation`, `StatusView::installation` and a flag in `PendingView`; the app's `find::queue_for` and `FoundQueue`, `read::status_at` and `pending_at`, `watch::watch_at`, `follow_at` and `watch_text_at`, and an `installation` argument of `wait::wait`; the CLI's `found_file` in place of `listed_file`). The locked app tests call `read::status`, `watch::watch`, `watch::follow` and `watch::watch_text` with today's arguments, and the locked core test `wait.rs` builds `WaitRequest` with all its fields, so those keep their signatures and fields.
- On the base, `status`, `pending`, `wait p1 901` and `watch p1 901` with an installation queue and no list give their usage lines (fact 1). Each case fails on an exit code, a document or a refusal of its own, not on a missing name.
- The CLI cases build their fixture on `crates/shipmaster-cli/tests/fixtures/run_support.rs` (`Case::new`, `clean_command`), with the data folder at `<root>/data home`, a space in its name as on macOS, and set `SHIPMASTER_HOME` on each command after `clean_command`. They run the program from `<root>/other` or from the project, with `PATH` set to the empty `bin` and the fixture's git, and fake `gh`, `codex`, `claude` and `shipcraft` that record any call; no case may call them.
- Most CLI cases compare the output with no file to the output of the same command with the file typed, line for line, and name the lines that differ (choice 10). The waits take up to two reads, 5 s apart; each command runs under a 40 s bound.
- Case 11 branches on `cfg!(target_os = "macos")`: on macOS it checks the Library folder and that `XDG_DATA_HOME` does not count; on Linux, the `.local/share` folder and `XDG_DATA_HOME`. The gate ran the macOS branch only. CI's `test` job runs the Linux branch on the pull request; since 2026-12-22 `test-macos` runs only after the merge and at night (`docs/github-ci.md`), so the macOS branch runs in CI after the merge.
- A folder that may not be read is given mode `0o000` and back `0o755` before the case checks anything; the cases run as a user who is not root.
- Cases 6, 10, 13 and 15 pass at RED: they are controls.

Unchanged: every command given a file; `report`, `item check`, `item new`, `run`, `queue`, `start`, `answer` and `close`; the list of item 142 and its texts; every usage line; every key and document version; the queue reader and its rules.

## Acceptance criteria (countable)

The cases are 1 to 18, in the order of the files. Case 1 is a locked case changed in place. The others are new.

In `crates/shipmaster-core/tests/refusal_kinds.rs` (changed in place):

1. `every_kind_has_its_frozen_name`: `installation_home_invalid` after `item_write_failed`, and 29 kinds. Fails at RED: 28 kinds.

In `crates/shipmaster-app/tests/data_folder.rs` (new):

2. `shipmaster_home_comes_first_for_every_rule`: for the three rules, with `HOME` unset, a folder or relative, and `XDG_DATA_HOME` unset, absolute or relative: an absolute `SHIPMASTER_HOME` that is not made yet, `/`, one with a last `/`, and one that is not UTF-8, each as given. Fails at RED.
3. `a_shipmaster_home_that_is_not_absolute_is_refused_never_ignored`: `""`, `x`, `./data`, `~/data`, `data /x` and one with a line end, for the three rules, with a usable `HOME`: the code, the three lines and `args`. Fails at RED.
4. `the_platform_folder_follows_home`: macOS with four values of `XDG_DATA_HOME`; Linux with an absolute one, and with none, empty, relative and `./xdg`; Windows with and without `HOME`: refused with the WSL text and no `args`. Fails at RED.
5. `with_no_usable_home_there_is_no_installation`: `HOME` unset, empty, relative, `./home`, missing and a file, for macOS and Linux, with and without `XDG_DATA_HOME`: `None`. Fails at RED.

In `crates/shipmaster-arch/tests/home_variables.rs` (new):

6. `every_test_that_runs_the_binary_sets_shipmaster_home`: a scratch folder of six files checks the check (its own line, a `#[path]` fixture, nested `include!`, a comment, a fixture that only runs the binary, a comment that names `CARGO_BIN_EXE_`); then every file of `crates/shipmaster-cli/tests`, at least 100 of which run the binary. Passes at RED (a control).
7. `only_the_entry_point_reads_the_home_variables`: the match itself on five lines; no source of `crates/*/src` but the CLI's reads one of the three names, and the CLI reads each. Fails at RED: the CLI reads `HOME` only.

In `crates/shipmaster-cli/tests/installation_queue.rs` (new):

8. `status_and_pending_read_the_installation_queue_from_any_folder`: from a folder outside every project, the project, the home folder and the data folder: `status --json`, `pending --json` and `status` are the output of the file typed, `file` is the installation file; a `SHIPMASTER_HOME` through a link in a parent folder gives the canonical file. Fails at RED: usage.
9. `the_installation_queue_comes_before_the_list`: a listed file that fits the project: `status --json` and `pending --json` name the installation file from the project and from outside, and `wait p1 901` reads its held lock (exit 10); with no `queue.toml`, the listed file from the project, and the list's refusal from outside, as today. Fails at RED.
10. `with_no_installation_queue_the_commands_behave_as_today`: a missing data folder, an empty one, `queue/` with only a state folder, `queue.toml` at the top and `queue/q.toml`: the seven forms of the four commands give their usage lines, and the data folder does not change. Passes at RED (a control).
11. `without_shipmaster_home_the_platform_folder_is_used`: as choice 3 and the facts above say for each OS; then `HOME` unset, relative or empty, with `XDG_DATA_HOME` set to a folder with a queue: the seven forms give their usage lines. Fails at RED.
12. `a_shipmaster_home_that_is_not_absolute_is_refused_before_the_list`: four values, the seven forms, with a listed file that fits and a folder the relative value would name: the refusal, in text and JSON; seven usage errors come before it. Fails at RED: the listed file is read.
13. `a_typed_file_never_reads_shipmaster_home`: `status`, `pending`, `wait` and `watch` with the file typed, `report` and `item check`: with `SHIPMASTER_HOME` empty, relative or missing, the bytes and the exit of the same command with it unset. Passes at RED (a control).
14. `a_link_or_another_kind_in_the_installation_place_is_refused`: eight forms (the data folder a link or a file, `queue` a link or a file, `queue.toml` a link, a link that leads nowhere, a folder or a fifo), the seven forms each: the refusal with its Why and `args`, nothing read through the link and the list not used; the data folder a link given with a last `/`, `/.` or `//`: the same refusal, which names the link without them; a folder that cannot be read: the prefix `cannot read <data>/queue: `; a `queue.toml` the reader refuses: the reader's refusal, as with the file typed. Fails at RED.
15. `inside_an_agent_session_nothing_reads_the_installation`: both markers, set and empty, with a good, a relative and an empty `SHIPMASTER_HOME`: the usage lines, no output that names the data folder, the data folder unchanged; a typed file still read. Passes at RED (a control).
16. `wait_prints_its_commands_without_the_file`: ready to merge, needs a person, stopped with no queue, and stopped behind another item of the project with `wip = 1`: each output is that of the file typed but for the one line of choice 10. Fails at RED.
17. `watch_reads_the_installation_queue_with_two_words`: `--json`, the text, `--follow` and `--after` are the output of the file typed; the `more` line with no file; an unknown project the same refusal; an events folder that is a link: the quoted folder; one word and four words: usage. Fails at RED.
18. `status_and_pending_print_their_own_commands_without_the_file`: an unlisted item that is done and an item that waits for a person: the `unlisted` line and the last line of `pending` with no file, `run --queue=` keeping the file; the JSON documents are those of the file typed. Fails at RED.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 1 and 2). Only case 1 of the older files changed, in place. Near this item, and as they are: `find_queue_file.rs` (all 11 cases of item 142, among them `with_no_list_the_usage_line_stays`, `a_session_gets_no_path` and `the_other_commands_keep_a_typed_path`), `wait.rs`, `watch.rs`, `watch_snapshots.rs`, `status*.rs`, `pending*.rs`, `program_name.rs`, `json_names.rs`, `json_errors.rs`, `json_snapshots.rs` and `session_guard_names.rs` of the CLI; `watch_use_case.rs`, `queue_use_case.rs` and `read_use_cases.rs` of the app; `wait.rs` and `refusal_kinds.rs`' other cases of the core; the arch tests (`os_specific.rs`, `app_surface.rs`, `entry_layer.rs`, `refusal_kinds.rs`).

| Boundary | Cases |
|---|---|
| The new code | 1 |
| `SHIPMASTER_HOME` first, as given | 2, 8 |
| A value that is not absolute, never ignored | 3, 12 |
| The platform's folder and `XDG_DATA_HOME` | 4, 11 |
| No usable `HOME` | 5, 11 |
| The two architecture tests | 6, 7 |
| The installation queue before the list | 9 |
| No installation queue: as today | 10 |
| A typed file never reads the variables | 13 |
| A link or another kind in the place | 14 |
| Inside a session | 15 |
| The texts of `wait`, `watch`, `status` and `pending` | 16, 17, 18 |

## Limits and open points for later items (not tested here)

- L1: the second architecture test matches a call with the literal name; a name held in a constant and read through it would escape. The first checks text: it looks for the text `"SHIPMASTER_HOME"`, so a file that only removes the variable (`env_remove("SHIPMASTER_HOME")`), or that takes `run_support.rs` and builds its own `Command` for the binary without it, would pass. Review catches these.
- L2: on Linux, the default folder through the built program was not run by this gate (macOS only); case 4 runs the rule on any host, and CI's Linux job runs case 11's Linux branch.
- L3: only the last part of `<data>`, `<data>/queue` and `queue.toml` is checked for a link; a link in a parent folder is followed (choice 5).
- L4: between the check of the place and the reader's read, a person could put a link in place of `queue.toml`; the reader then follows it, as it does for a typed file.
- L5: until item A2, the commands that `pending` and `wait` print for `start`, `answer`, `close` and `run --queue=` name the installation file, quoted; until item E, the usage lines still show `<file>`.
- L6: until item A2, `SHIPMASTER_HOME` reaches agent sessions (decision 8). No session reads the installation queue meanwhile: every command skips it inside a session (case 15).
- L7: native Windows refuses (choice 4), as every OS-specific operation does before ADR-011 stage 2.
- L8: an installation queue that names a project whose folder holds the data folder is refused by the queue reader (`queue_file_inside_project`), as a typed file is (read in the reader, not run); item B's `project add` refuses such a project before it is written.
- L9: three texts of choice 10 are not tested here: the quoted folder of `wait`'s refusal of a queue lock it cannot read, the quoted log in `wait`'s "still going" end (exit 20), and the `status` command of a `pending` entry whose reason `pending` does not know. Each is made by the same rule as the tested ones. The other places of `wait`, `status`, `pending` and `watch` that print the file say which file was read, or print a command of item A2 (`start`, `answer`, `close`, `run --queue=`), or show evidence (read in the code).
- L10: a data folder whose parent is a file, or a folder that cannot be entered, gives `cannot read <path>: ...` and the list is not read. This holds for the platform's folder too, with no `SHIPMASTER_HOME`: a `HOME` whose `Library` cannot be entered, or on Linux an `XDG_DATA_HOME` that leads through a file, refuses `status` with no file where today the list would be read. The person fixes the folder or types the file.

## Pre-RED gate

- Anchor: 25b8892
- Result: passed
- Cases: 18
- Product lines: 364

## Expected size

18 cases: 17 new and 1 changed in place; 4 of the new ones are controls. The cap is 24. At RED, 14 fail.

Product lines, measured against main at 25b8892, without tests and docs: 364 added and 49 removed (fact 3), 495 at the factor 1.36. Tests: 1,331 lines in three new files (904, 231 and 196), and 2 added and 1 removed lines in one older file. Docs: 5 changed lines in three files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the texts become an item of their own, to land before item A2: this item keeps the data folder, the order, the code and the architecture tests (cases 1 to 15 and 17 without its `more` line and its quoted folder), and the next one changes the texts (case 16, case 18 and those two parts of case 17).

## For the desktop app

> Nothing changes for the app while it passes a file: every command and document stays as it is. When the app calls `shipmaster status --json` or `shipmaster pending --json` with no file, it gets the installation queue, `queue/queue.toml` in Shipmaster's data folder (`SHIPMASTER_HOME`, else `~/Library/Application Support/Shipmaster` on macOS), when that file exists, and `file` is its canonical path; bind answers to that `file` as before. Without it, the commands behave as today. A new refusal code, `installation_home_invalid`, with `args.path`, says that `SHIPMASTER_HOME` is not an absolute path or that the data folder, `queue` or `queue.toml` is a link or not of its kind. The app keeps its path field until item C (ADR-018 decision 11).
