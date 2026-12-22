# Item 154: The parts that item ready calls land before its command

Lane: behavior
Area: app, card, item-files, queue, refusal
Branch: item/154-item-ready-parts

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- `item check` no longer gives the note `anchor_behind` for an item that is done (the follow-up of item 104 that item 105 moved to item 106, and item 106's split moves here).
- Item 152's reason for a text that is not TOML becomes one line, the parser's message with no excerpt of the text, since item 106's command prints it on its Why line (item 106, choice 18).
- The queue reader gains `QueueFile::check_text`, every check of its read on a text in memory (1 MiB included), and `is_project_name`, its rule for a project's name. Item 106 runs the first on the edited file before it writes it (its choice 12), and the second on `<project>` (its choice 16).
- The core gains five refusal kinds, `queue_file_not_listed`, `queue_project_unknown`, `item_not_ready`, `queue_file_changed` and `queue_write_failed`, after `installation_home_invalid` (34 kinds); the argument key `blocked_by`; and the refusal of `shipmaster item ready` inside an agent session, with `SessionCommand::ItemReady` in the app. No command gives them yet: item 106 is the first.
- The app's `item check` reads an item's state through a private `judge` that takes the project as a queue file names it and the item locks to read (choice 5). `item check` gives it the project's folder alone and no item locks, so its output does not change.

Order: after items 152 and 153, which are on main (e1f4789). This item must be on main before item 106's RED, since item 106's GREEN calls it and item 106's case 6 checks its one-line reason. Item 106 comes next.

Status: draft by Claude, 2026-12-22. Item 106's contract, adapted to ADR-018 the same day, measured its whole change at 533 added product lines, 725 at the factor 1.36, under the limit of 735 by 10. Item 152's GREEN came in 18% over its expected size, so that margin was too small, and item 106 split in two before its RED (item 106, choice 19): this item is the first part. The split partitions the gate's tests and code and adds no behavior; three of this item's six cases are new tests of parts that item 106's command reached only through the command line (cases 3 to 5). The pre-RED gate ran the same day in a scratch clone of main at e1f4789, as stacked commits: this item's RED, then its GREEN, then item 106's RED and GREEN on top, with every case as below. "Run" below means that gate, on macOS only, with real git and fakes of `gh`, `shipcraft` and the agents, which no case calls. "Read" means read in the code, not run.
- choice 1: what lands here. The parts of item 106 that need no command, so that item 106 keeps the command alone and both parts stay well under the limit after an overrun like item 152's. Each part is reached by a case of its own here (cases 1 to 6), but for the plumbing of choice 5, which changes no output. No command calls them yet, so no release has a text of item 106 without its command, as item 152 left its edit for item 106 to call.
- choice 2: the refusal kinds are item 106's five codes, in this order after `INSTALLATION_HOME_INVALID`, as constants of `refusal_code` and variants at the end of `RefusalCode::ALL`. `refusal_arg::BLOCKED_BY` is `blocked_by`, item 106's argument of `item_not_ready`. A kind that no site gives yet is allowed by item 082's rule, as item 153's was before its command.
- choice 3: the one-line reason (item 106, choice 18). Item 152's `Unchecked("not TOML: ...")` carried `toml_edit`'s whole report: the line and column, an excerpt of the edited text with its `\r`, a caret, and the message, on several lines. The GREEN changes the one place that makes it, `lists` in `crates/shipmaster-adapter-item-files/src/queue_edit.rs`, to `not TOML: ` followed by the words of `TomlError::message()` joined by one space. That function reads both the file before the edit and the result, so both are one line. The text is frozen for the forms of case 2: ``not TOML: invalid array expected `]` ``. Item 152's locked case checks only the prefix `not TOML: `, so it keeps passing.
- choice 4: `item check` leaves out `anchor_behind` when a block is `item_finished`. The record keeps `anchor_on_main` and `anchor_behind`: only the note goes (item 106's former choice 15).
- choice 5: the app's check takes two more inputs, behind `item check`'s command line: the project as the queue file names it (`QueueProject`, its name and path) and the item locks to read (`ItemLocks`). `item check` passes a nameless project with the folder's path and `NoItemLocks`, as before, so it still reads no item lock (item 106, choice 8). Item 106 passes the queue's project and `ItemLockFiles` of `<file>.orq`; the reason `a shipmaster queue holds its item lock` that a held lock gives is item 106's, since only its command reaches it.
- choice 6: `QueueFile::check_text(file, text)` runs every check of `read` on `text` as the file `file` (its canonical path, with one hard link), the 1 MiB limit included: a longer text is refused with `queue_file_unreadable` and the Why `<file> would be larger than 1 MiB`. For a text of at most 1 MiB that a file with one hard link holds, it gives what `read` of that file gives, the refusal included; `read` of a larger file says `is larger than 1 MiB`.
- choice 7: `is_project_name(name)` is the reader's rule for a project's name: 1 to 40 of `a` to `z`, `0` to `9` and `-`, starting with a letter or digit. Item 106 refuses with its usage line a `<project>` that breaks it (its choice 16).
- choice 8: the refusal of `item ready` in an agent session is item 106's text, as its contract froze it, with `SHIPMASTER_SESSION` (or the marker that is set) named first, like `item new`'s (item 105, choice 8). `rules::session_refusal(SessionCommand::ItemReady, env)` gives it inside a session and `None` outside.
- choice 9: the split (item 106, choice 19). Item 106 measured 533 added product lines and 18 cases. This item has 99 (135 measured) and 6 cases; item 106 keeps 436 (593 measured) and 15 cases. The orchestrating session gave it the id 154, the first free id.

Sources: ADR-018 (decision 11); ADR-013 (section 4); items 082, 104 (the follow-up), 105, 106 (its contract adapted to ADR-018, choices 8, 12, 15, 16 and 18), 152 and 153; the follow-up of item 152's review; `docs/specs/spec-04-cli.md`.

## Discovery card

- Problem:
  - Item 106, `shipmaster item ready`, measured 725 product lines with the factor, 10 under the limit, while item 152's GREEN came in 18% over its expected size: one item would likely stop above the limit after its RED.
  - `item check` tells a person to run the pre-RED gate again for an item that is done, and item 152's reason for a text that is not TOML spans several lines with an excerpt of the file, which item 106 would print on a Why line.
- Success signal:
  - `item check` gives no `anchor_behind` note for a done item; `move_to_now`'s reason for a text that is not TOML is one line.
  - The queue reader checks a text as it checks the file that holds it, and names a project by its rule; the five kinds and the session refusal are there for item 106, and item 106 is left with its command alone, under the limit with room for an 18% overrun.
- Out of this item:
  - the command `shipmaster item ready`, its document, its texts but the session refusal, and every refusal that gives the five kinds (item 106);
  - the reason `a shipmaster queue holds its item lock` and the read of the queue's item locks (item 106, choice 8);
  - `item unready`, `--rev` and `stale_card` (item 113).
- Process:
  - RED stubs: the five constants in `refusal_code` (`crates/shipmaster-core/src/lib.rs`), after `INSTALLATION_HOME_INVALID`, with no `RefusalCode` variant; `item_ready_session_refusal` in `crates/shipmaster-core/src/item_ready.rs` (new) that gives `Refusal::new("", "", "", "")`; `SessionCommand::ItemReady` and its arm in `crates/shipmaster-app/src/rules.rs`; `QueueFile::check_text` that gives `Err(QueueRefused::new(Refusal::new("", "", "", ""), None))` and `is_project_name` that gives `false` in `crates/shipmaster-adapter-item-files/src/queue_file.rs`, with the re-export. A stub's unused argument takes a leading `_`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Read and run on main at e1f4789: item 152's `move_to_now` gives `Unchecked` with `toml_edit`'s whole report for a text that is not TOML (case 2 at RED); `ReadyMark::read` gives the note `anchor_behind` whenever the anchor is behind, also with `item_finished` (case 6 at RED); `QueueFile` has `read` only, and the reader's name rule is the private `is_name`. `RefusalCode::ALL` has 29 kinds.
2. Run, at this item's RED commit (c72495c) on e1f4789, the five test files of the cases: 6 failures, each on the first assertion that checks this item's behavior: case 1 on 29 kinds where 34 are expected; case 2 on the multi-line `not TOML: TOML parse error at line 3, column 11` with its excerpt where the one line is expected; case 3 on the stub's refusal where `read` gives a spec; case 4 on `p1`; case 5 on an empty What line; case 6 on the note `anchor_behind` of a closed item (its first assertion, that the note is there before the closing, passes as a control). `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed.
3. Run, the whole workspace: at the RED commit, 1,889 passes and the 6 failures of fact 2 (main's 1,890 passes, case 1 among them); at the GREEN commit (062aebe), 1,895 passes and no failure: main's 1,890 and the 5 new cases. The test files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed at both.
4. Run, against main at e1f4789, the RED and the GREEN together add 99 product lines and remove 10 (`git diff --numstat`, files under `crates/*/src/`): the core 49 (`lib.rs` 30, `item_ready.rs` 17, `ready_mark.rs` 2), the item-files adapter 26 (`queue_file.rs` 20, `queue_edit.rs` 5, `lib.rs` 1) and the app 24 (`item.rs` 21, `rules.rs` 3). The RED's stubs are 38 of them. At the factor 1.36 that is 135 expected lines.
5. Run, item 106's RED and GREEN stacked on this item's GREEN (item 106, facts 2, 3 and 10): with this item under it, item 106 adds 436 product lines and no stub, and the whole workspace passes at its GREEN. The product code at the top of the four commits is the gate's unsplit item 106 but for three comments that name this item.

## Behavior

### `item check`

The note `anchor_behind` is left out when `blocked_by` holds `item_finished`. Everything else is as item 104 made it: the text view, the document, `record.anchor_on_main` and `record.anchor_behind`, the exits and the refusals.

### The queue reader

`QueueFile::check_text(&self, file, text)` gives `Ok(spec)` or `Err(refusal)` as `read(file)` gives them for a file that holds `text`, and refuses a text longer than 1 MiB with `queue_file_unreadable`, Why `<file> would be larger than 1 MiB`, `<file>` shown as the reader shows it. `is_project_name(name)` is `true` exactly for a project's name by the reader's rule.

### The queue edit

`move_to_now`'s `MoveError::Unchecked` for a text that does not parse, before or after the edit, is `not TOML: ` and the words of the parser's message joined by one space: one line, with no `\r`, `\n`, `|` or `^`.

### The core and the app

`RefusalCode::ALL` has 34 kinds, the five new ones last. `item_ready_session_refusal(marker)` gives item 106's refusal (below). `rules::session_refusal(SessionCommand::ItemReady, env)` gives it with `SHIPMASTER_SESSION` inside an agent session, `None` outside.

### Docs (the GREEN's edits)

- `docs/specs/spec-04-cli.md`, the bullet of `shipmaster item check`: "then `note: <code>: <text>` for each note (`anchor_behind`)" becomes "then `note: <code>: <text>` for each note (`anchor_behind`, left out when the item is done, item 154)".
- `docs/adr/adr-013.md`: "Implementation at main" names item 154 as built (the parts that `shipmaster item ready` calls: the queue reader's check of a text, the five refusal kinds, the one-line reason of item 152's edit and the note of a done item) and item 106 as not built yet.

## Frozen interface

```rust
// shipmaster_core::refusal_code, after INSTALLATION_HOME_INVALID
pub const QUEUE_FILE_NOT_LISTED: &str = "queue_file_not_listed";
pub const QUEUE_PROJECT_UNKNOWN: &str = "queue_project_unknown";
pub const ITEM_NOT_READY: &str = "item_not_ready";
pub const QUEUE_FILE_CHANGED: &str = "queue_file_changed";
pub const QUEUE_WRITE_FAILED: &str = "queue_write_failed";
// shipmaster_core::RefusalCode gains QueueFileNotListed, QueueProjectUnknown, ItemNotReady,
// QueueFileChanged and QueueWriteFailed, in this order at the end of ALL (34 codes).
// shipmaster_core::refusal_arg
pub const BLOCKED_BY: &str = "blocked_by";
// shipmaster_core
pub fn item_ready_session_refusal(marker: &str) -> Refusal;
// shipmaster_app::rules::SessionCommand gains ItemReady, after ItemNew.

// shipmaster_adapter_item_files
impl QueueFile {
    pub fn check_text(&self, file: &Path, text: &str) -> Result<QueueSpec, QueueRefused>;
}
pub fn is_project_name(name: &str) -> bool;
// move_to_now (item 152, as it is on main): MoveError::Unchecked's text for a text that does
// not parse: "not TOML: " + the words of toml_edit's TomlError::message() joined by one space.
```

The refusal of `item_ready_session_refusal("SHIPMASTER_SESSION")`, `by` `shipmaster`, code `item_in_agent_session`, no `args`:

```text
shipmaster refused: shipmaster item ready does not run inside an agent session that shipmaster started
Why: SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person
Next: run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item ready again
```

Facts that keep the RED right:
- Names that exist only once the RED's stubs are there: the five `refusal_code` constants, `item_ready_session_refusal`, `SessionCommand::ItemReady`, `QueueFile::check_text` and `is_project_name`. `RefusalCode`'s variants and `BLOCKED_BY` are the GREEN's, and no case names them but through `ALL`.
- Case 6 builds its fixture with `crates/shipmaster-cli/tests/fixtures/run_support.rs` (`#[path = "fixtures/run_support.rs"] mod support;` and `include!("fixtures/me.rs")`): a repository on `main` with a code commit, the complete card of item 901 anchored there, a second code commit, `bin` with a `git` that runs the real one and fakes of `shipcraft`, `gh`, `codex` and `claude` that write a `ran` file and exit 97, and `PATH` set to `bin` alone. A `closed` row of item 901 in `.git/orq/journal.jsonl` makes it done.
- Cases 3 and 4 use a scratch folder under `CARGO_TARGET_TMPDIR` with `orq/` and `queues/q.toml`, whose projects table names `orq` at `../orq`.

Unchanged: every command, line, exit code and key but the note of choice 4; `item check`'s usage line, refusals and document keys; the queue reader's rules and the texts of `read`; item 152's other texts; item 153's texts.

## Acceptance criteria (countable)

The cases are 1 to 6, in the order of the files. Case 1 is a locked case changed in place. The others are new.

In `crates/shipmaster-core/tests/refusal_kinds.rs` (changed in place):

1. `every_kind_has_its_frozen_name`: the five new codes after `installation_home_invalid`, and 34 kinds. Fails at RED: 29 kinds.

In `crates/shipmaster-adapter-item-files/tests/queue_edit_one_line.rs` (new):

2. `a_text_that_is_not_toml_gives_one_line`: `move_to_now` on a CRLF file whose `now` has no `]`, on two values with no `,` between them, and on the `,`-at-line-start form whose result does not parse: `Unchecked` is exactly ``not TOML: invalid array expected `]` ``, with no line end, `|` or `^`. Fails at RED: the multi-line report.

In `crates/shipmaster-adapter-item-files/tests/queue_file_check_text.rs` (new):

3. `a_text_is_checked_as_the_reader_reads_its_file`: for four texts, `check_text` on the file that holds each gives what `read` gives: a valid file with a comment, an entry named twice, an entry of a project the file does not name, and a text that is not TOML; then a text over 1 MiB: `queue_file_unreadable` whose Why ends with `would be larger than 1 MiB`. Fails at RED: the stub's refusal.
4. `a_project_name_follows_the_readers_rule`: `p1`, `orq`, `a-b`, `9` and 40 `a` are names; ``, `P1`, `p_1`, `-p`, `p 1`, `p.1` and 41 `a` are not. Fails at RED: `p1`.

In `crates/shipmaster-app/tests/item_ready_session.rs` (new):

5. `item_ready_refuses_inside_an_agent_session`: inside a session, the exact What, Why and Next lines above, the kind `item_in_agent_session` and no `args`; outside one, `None`. Fails at RED: an empty What line.

In `crates/shipmaster-cli/tests/item_check_done.rs` (new):

6. `a_done_item_has_no_anchor_behind_note_in_its_check`: `item check --json` after a code commit: the note; after a `closed` row: `notes` empty, `record.anchor_behind` 1 and `item_finished` first; no fake tool ran. Fails at RED: the note is there.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 2 and 3). Only case 1 of the older files changed, in place. Near this item, and as they are: item 103's `item_check.rs`, item 104's `item_check_main.rs` (its `anchor_behind` cases have no closing), item 105's `item_new.rs` and `session_guard_names.rs`, `refusal_codes.rs` of the core, the app's `rules.rs`, `ready_card.rs` and `ready_parts.rs` of the core; `queue_file*.rs`, `queue_paths.rs` and `queue_refusal_codes.rs` of the reader; item 152's `queue_edit.rs` (its `not TOML: ` case checks the prefix only); the arch tests, `app_surface.rs` included.

| Boundary | Cases |
|---|---|
| Each code | 1 |
| The one-line `not TOML` reason, before and after the edit | 2 |
| A text as its file: accepted, refused, too large | 3 |
| A project's name | 4 |
| Inside a session, outside one | 5 |
| The note of a done item | 6 |

## Limits and open points for later items (not tested here)

- L1: the five kinds, `blocked_by` and the session refusal of `item ready` have no command that gives them until item 106. A release between the two lists the kinds in `RefusalCode::ALL` and no command gives them.
- L2: the plumbing of choice 5 has no case of its own: `item check`'s cases show that its output does not change, and item 106's case 4 reaches the item locks.
- L3: `check_text` takes the file as having one hard link: it reads no file, so the check of `read` that a queue file has exactly one hard link is not made on a text. Item 106 runs it on the bytes it reads again under its edit lock, from a file that `read` accepted before it took the lock.
- L4: the one-line reason drops the line and column of the parser's report; a person finds the place by the message alone.
- L5: the gate ran on macOS only. CI's Linux job runs the cases.

## Pre-RED gate

- Anchor: e1f4789
- Result: passed
- Cases: 6
- Product lines: 99
- Adversarial check: e1f4789

The adversarial check: the review of 2026-12-22, by another session, read item 106's unsplit contract and its gate on e1f4789 and found no blocking issue; it did not read this split, which moves item 106's cases and code into two items without changing them and adds three cases.

## Expected size

6 cases: 5 new and 1 changed in place. The cap is 24. At RED, 6 fail.

Product lines, measured against main at e1f4789, without tests and docs: 99 added and 10 removed (fact 4), 135 at the factor 1.36, far under the limit of 735; an overrun of 18%, as item 152's, would give 117 added and 159 measured. The core has 49 (`lib.rs` 30, `item_ready.rs` 17, `ready_mark.rs` 2), the item-files adapter 26 (`queue_file.rs` 20, `queue_edit.rs` 5, `lib.rs` 1) and the app 24 (`item.rs` 21, `rules.rs` 3). The RED's stubs are 38 of them. Tests: 216 lines in four new files (86, 68, 32 and 30), 6 added and 1 removed in one older one. Docs: about 3 changed lines in two files.

The item needs no split. The two parts are uneven on purpose: item 106's command does not split without a part that writes the queue file before its checks or prints texts that the second part changes (item 106, choice 19).

## For the desktop app

> Changed: `shipmaster item check --json` no longer gives the note `anchor_behind` in `notes` when `blocked_by` holds `item_finished`; `record.anchor_behind` stays. Nothing else changes for the app: the five new codes come with item 106's `shipmaster item ready`, which no release has yet.
