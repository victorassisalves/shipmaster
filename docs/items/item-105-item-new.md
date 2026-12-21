# Item 105: A person starts a new card in the house form

Lane: behavior
Area: app, card, cli, item-files, json, refusal
Branch: item/105-item-new

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- A new command, `shipmaster item new <project> <id> <slug> [--json]`, writes one new item file, `docs/items/item-<id>-<slug>.md`, in the project's checkout. The file is a template in the house form of items 102 to 104: a heading for each section that holds a part of the ready card, with `## Choices` for the choices (items 102 to 104 write them as `- choice <n>:` bullets, which the card also takes), each part of the ready card left empty, and fill markers only where no part of the card is judged. It leaves out `## Measured for this item` and `## For the desktop app`, which hold no part of the card. So `shipmaster item check` lists exactly what a person still writes.
- It never overwrites anything and never commits. It refuses an id that already has an entry in `docs/items`, a bad id or slug, a project that is not a folder, and a call inside an agent session. It writes the one file, and `docs` and `docs/items` when they are missing; nothing else.
- A new document, `shipmaster-item-new` v1, and three refusal codes: `item_in_agent_session`, `item_id_taken` and `item_write_failed`.

Order: after item 104, which is on main. Nothing else comes before it. Item 106 (`item ready`) comes next.

Status: draft by Claude, 2026-12-21. The pre-RED gate ran the same day in a scratch clone of main at aa120c2: the RED, then the GREEN, with every case as below. "Run" below means that gate, on macOS only, with real git and no agent, `gh` or `shipcraft` (the command calls none). "Read" means read in the code, not run. The built program was driven on many ids, slugs and folders, in and out of git, and on the clone's own `docs/items` (facts 4 to 7). Another session reviewed this file and its prototype the same day: it ran the whole workspace at the RED and at the GREEN again (the same 11 failures, then 1,864 passes), drove the built program on links, folders it cannot write, a refusal that removes the `docs` it made, parallel calls and git checkouts, and corrected sentences that were not true (L3, L9, choice 9 and the headings). No case, text, exit or key changed.
- choice 1: the id is looked for in the checkout only, not on `main`. The reasons: `file_at_base` and `BaseHistory::has_file` of item 104 read one exact path, and an id needs every name `item-<id>-*.md`, so `main` would need a new read of git, and `BaseHistory` never gains a required method; the command must work in a folder that is not a git checkout, as `item check` does; the local `main` can be behind `origin/main` (item 104, L6), so a read of it would still miss a card that a PR has landed; and `item check` already catches the case: right after `item new` it says `not_on_main`, and once the two files meet on one branch it refuses with `item_file_ambiguous` (fact 6). The limit is L1.
- choice 2: the command takes the id. There is no "next id", because ids are reserved in plans before their file exists. ADR-013 lists this as a proposal of the draft of 2026-12-12, not as a decision. The orchestrating session took it as proposed on 2026-12-21, under Victor's standing delegation for the orq items; a later item can change it. No lettered open question of ADR-013 is to be answered before item 105.
- choice 3: the title is the slug with a space for each `-` and its first letter in upper case: `a-person-starts-a-card` gives `A person starts a card`. A slug has at most 60 characters, so the title is never too long. The person rewrites it in the user's words. There is no `--title` and no `--lane`: ADR-013's command has three arguments, and both can be added later without a change to this document. A slug that only repeats the id gives `title_is_id`, which the check shows (case 4).
- choice 4: the template leaves each part of the card empty, so each one is a gap of its own code and owner. It holds no fill marker where a part is judged, because the reader counts a marker as text there: a marker on a Problem, Success signal or Process bullet, on a numbered line or in the interface makes that part met. It writes no `Lane:` and no `Area:` line: a `Lane:` line with a marker or with no value makes the whole file `unread` (fact 8), so one marker line tells the person to write both. It writes no `- Source:` bullet, whose marker would become a url. It writes no fence, since a marker inside a fence is not counted. The record's lines are there with no value, so their gaps stay and no marker is needed.
- choice 5: an id is taken when `docs/items` has an entry of any kind whose name starts with `item-<id>-` and ends with `.md`, the reader's own pattern: a file, a folder, a link, also one that leads nowhere. The reader skips a folder and a link that leads nowhere (it asks `is_file`), so `item new` lists the names itself. A file with a title only, such as those of items 105 to 107 and 112 to 114 on main, is taken: a person edits it, and `item new` does not write it again (fact 7).
- choice 6: `docs` and `docs/items` are made when they are missing, one at a time. Each that is there must be a folder inside the project's canonical folder once links are followed, else `item_write_failed`; so a link to a folder inside the project is followed, and one that leads outside is refused before anything is made there. On any refusal, the folders that this call made are removed again.
- choice 7: the file is made with `create_new` (it fails when any entry has that name, a link included, and never follows one), written, and synced. A failed write removes the file. A name taken between the listing and the create gives `item_id_taken` with that one file.
- choice 8: inside an agent session the command is refused in the app layer, as ADR-013 section 3 says for every item command that writes, with a code of its own, `item_in_agent_session`, which the later item commands that write can share. The order is that of `shipmaster run` and the others (`session_guard_names.rs`): the usage check first, then the session, before any path is read. ADR-014 is not contradicted: a manager's findings become a card through `item new` from its structured output, which Shipmaster's own process or a person runs, never the session itself.
- choice 9: the refusals come in this order: `argument_not_utf8` (read with the arguments, before the session, as for every command), `item_in_agent_session`, `project_not_found`, `item_write_failed` for the folders, `item_id_taken`, then `item_write_failed` for the file. Their `args` name the folder under `path`, as typed, and the texts print it as typed (item 103, choice 9).
- choice 10: a document is needed: ADR-013 names `shipmaster-item-new` v1, and the app must learn the path that was written without knowing the layout of the folders. It holds no ready card and no `rev`: the app calls `item check` next, and one judge in one document is enough (item 104, choice 10, for `rev`).
- choice 11: the text view is two lines, as `shipmaster start` prints them: what was written, then a `Next:` line with the command to run. The command goes through `PendingCommand`, so each argument is quoted by `pending_shell_quote`; the project is its canonical path, with control characters dropped.
- choice 12: `item` alone, and any first word but `new`, keep item 103's usage line and `command` `item check` (item 103's case 11 does not change). When the first word after `item` that does not start with `-` is `new`, a usage error and a refusal of an argument that is not UTF-8 name `item new`; the command line and `argv` read that word by the same rule.

Sources: ADR-013 (sections 1 and 3, "JSON documents", the order, the open questions); ADR-014 (a manager's findings become cards through `item new`); items 102, 103 and 104; the audit of 2026-12-17 of items 105 to 114 (a title-only file is edited, not written again; no marker in a fence; `argv` names one word); `docs/specs/spec-04-cli.md`, `spec-05-queue-and-limits.md` and `spec-06-environment-contract.md`.

## Discovery card

- Problem:
  - Shipmaster can judge a card (items 102 to 104), but a person or a manager starts each card by copying an old item file by hand. The copy keeps text of another item, and nothing says which parts are still missing.
  - A copy can also land on an id that already has a file, which makes the id name two files.
- Success signal:
  - `shipmaster item new <project> <id> <slug>` writes one file in the house form, and `shipmaster item check <project> <id>` on it lists exactly the parts the template leaves for a person: 14 gaps, with the owners `owner`, `pm` and `prep`.
  - The command never overwrites an entry, never commits, writes nothing else, and is refused inside an agent session.
- Out of this item:
  - the id on `main` (choice 1, L1);
  - a next id, `--title` and `--lane` (choices 2 and 3);
  - `item ready`, `unready`, `set` and `land` (items 106, 113, 112 and 114);
  - any change of `item check`, `status` or their documents;
  - leaving out the `anchor_behind` note of `item check` for an item that is done (a follow-up of item 104), which goes to item 106 with the mark.
- Process:
  - RED stubs: the three constants `ITEM_IN_AGENT_SESSION`, `ITEM_ID_TAKEN` and `ITEM_WRITE_FAILED` in `refusal_code` (`crates/shipmaster-core/src/lib.rs`), after `ITEM_FILE_AMBIGUOUS`. Nothing else: no `RefusalCode` variant, no template, no app module, no CLI arm.
  - The RED adds the golden file `shipmaster-item-new.json`, adds one sentence to the golden folder's README by hand, and commits them with the tests, the stubs and the lock.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: at the RED commit, the whole workspace had 1,853 passes and 11 failures: case 1 (25 kinds where 28 are expected) and the ten cases of `item_new.rs`, since main has no `item new`: it prints item 103's usage line and exits 2. Cases 2, 3, 4, 5 and 10 fail on the exit 2 where 0 is expected, cases 6, 7, 9 and 11 on the exit 2 where 1 is expected, and case 8 on the usage line of `item check` where that of `item new` is expected. Case 12 passes (a control). `cargo fmt --check` and clippy with `-D warnings` passed.
2. Run: at the GREEN commit, the whole workspace passed (1,864 tests), with this file in place of the item 105 file of main. The test files and the golden file at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed. Item 103's `item_check.rs` (its usage case among them), item 104's `item_check_main.rs`, `argv_utf8.rs` and `session_guard_names.rs` pass unchanged.
3. Run: against main at aa120c2, the RED and the GREEN together add 388 product lines and remove 14 (`git diff --numstat` over `crates/*/src`); the RED's stubs are 6 of the added lines. At the factor 1.36 that is 527 expected lines.
4. Run, with the GREEN, by the built program, from another folder and with no tool on `PATH`:
   - ids `1`, `160`, `a_1`, `0` and `zz9`, with slugs `a`, `a-person-starts-a-card`, `x`, `9-lives` and `item-zz9`: each file written, exit 0; `160` again with another slug: `item_id_taken`;
   - the slugs `` (empty), `A`, `a_b`, `a--b`, `-a`, `a-`, `é`, `a.md`, `a/b` and 61 letters, and the ids `_1`, `A1`, `1-2`, 41 letters and a path: the usage line of `item new`, exit 2;
   - a folder named `prøject ✓ it's`: written; the `Next:` line and `check_command` quote it as `'.../prøject ✓ it'\''s'`; a folder name with only safe characters is not quoted;
   - `item check` on the new file: the 14 gap lines of case 4, then the blocks of item 104, then `... is not ready: 14 gaps in docs/items/item-160-a-person-starts-a-card.md`;
   - the project through a link: written in the target; `docs/items` a link to a folder inside the project: written there; `docs/items` a link outside, and `docs` a link outside: `docs/items is not a folder inside the project's folder`, and the outside folder stays empty;
   - a project folder that may not be written (no `docs`): `creating docs/items failed: Permission denied (os error 13)`; `docs` that may not be written: the same; `docs/items` that may not be written: `creating the file failed: ...`; `docs/items` that may not be listed: `listing docs/items failed: ...`. Nothing was left in any of them;
   - a link that leads nowhere, a folder and a file with a title only, each named `item-<n>-*.md`: `item_id_taken` naming it;
   - with `SHIPMASTER_SESSION=1`, and with `ORQ_SESSION` set and empty: `item_in_agent_session`, exit 1, and no file.
5. Run, with the GREEN, in a git checkout: the file is the one untracked path (`?? docs/items/item-40-in-git.md`), `HEAD` and the log do not change, and `item check` then says `not_on_main`. In a linked worktree given as the project, the file is again the one untracked path.
6. Run, with the GREEN: a checkout on an older branch, while `main` has `item-40-in-git.md`: `item new` writes `item-40-other-slug.md` (choice 1). Once the branch is merged into `main`, `item check` refuses with `item_file_ambiguous`, exit 1, naming both files.
7. Run, with the GREEN, in the clone of main: `item new . 105 x`, `106 x` and `113 x` are refused with `item_id_taken`, naming `item-105-item-new.md`, `item-106-item-ready.md` and `item-113-item-unready.md`. `item new . 160 a-person-starts-a-card` wrote one untracked file, and `item check` gave its 14 gaps and `not_on_main`.
8. Read: the item-files reader (`parse` in `crates/shipmaster-adapter-item-files/src/lib.rs`) takes a `Lane:` value of `behavior` or `mechanical` only, and refuses any other, the empty one included, so the file is `unread`; an `Area:` line with no name is a gap, and a name that is not an area makes the file `unread`. A bullet or a criterion has text when it holds a letter or a digit (`has_text`), so a marker there counts as text. A marker is counted outside fences only, and not right after a backtick. A record line with no value (`- Anchor:`) keeps its gap.
9. Read: `ItemFiles::find` keeps only names that start with `item-<id>-` and end with `.md` and are files once links are followed (`is_file`). So a folder or a link that leads nowhere is not loaded, and `item check` says `item_file_missing` for it (the follow-up of item 103).
10. Read: `session_guard_names.rs` runs the write commands with missing paths inside a session, and usage forms: usage is exit 2 before the guard, and the guard comes before any read. `item new` follows it (case 9).
11. Read: `argv::decode` names every argument that is not UTF-8 after `item` with `command` `item check` on main; the GREEN names `item new` when the first word after `item` that does not start with `-` is `new`.
12. Run: this file, put in place of `docs/items/item-105-item-new.md` in the clone with the GREEN, gave the one gap `adversarial` (its record has no check line yet), and the block `differs_from_main`, since `main` holds the file with a title only.

## Behavior

### The command

`shipmaster item new <project> <id> <slug> [--json]`:
- `<project>` is a folder path, absolute or relative to the working folder, links followed, as for `item check`.
- `<id>` is an item id: 1 to 40 of `a` to `z`, `0` to `9` and `_`, the first not `_`.
- `<slug>` is 1 to 60 of `a` to `z` and `0` to `9`, in words joined by one `-`: no `-` at either end, no two in a row, no capital, no other character.
- `--json` may stand anywhere after `item`, once or more. Any other argument that starts with `-` is a usage error, and so is another number of words.
- In order: an argument that is not UTF-8 (choice 12); the usage check; the session (refused when `SHIPMASTER_SESSION` or `ORQ_SESSION` is set, also empty); the project (it must be a folder); `docs`, then `docs/items` (each made when missing, else it must be a folder inside the project's canonical folder once links are followed); the listing of `docs/items` (an entry of any kind named `item-<id>-*.md` refuses); then the new file, made only when no entry has its name, written and synced.
- It writes `docs/items/item-<id>-<slug>.md`, and `docs` and `docs/items` when they are missing. It writes nothing else, reads no queue file, calls no git and never commits. A refusal leaves nothing that this call made.
- Exit 0 when it wrote the file; 1 on a refusal; 2 for usage.

### The new file

The title is the slug with a space for each `-`, its first letter in upper case. The file, for the id `<id>` and that title, byte for byte, with one line end at the end:

````text
# Item <id>: <title>

<fill: a Lane: line, behavior or mechanical, and an Area: line with the areas it touches>

<fill: what changes, in a few bullets; what must come before this item>

## Discovery card

- Problem:
- Success signal:
- Out of this item:
- Process:

## Choices

## Behavior

<fill: what the program does, with its exact texts and exit codes>

## Frozen interface

## Acceptance criteria (countable)

## Limits and open points for later items (not tested here)

<fill: what this item leaves out, and why>

## Pre-RED gate

- Anchor:
- Result:
- Cases:
- Product lines:
- Adversarial check:

## Expected size

<fill: the cases, and the product lines measured against main>
````

`item check` judges it as a behavior item (no `Lane:` line), with these 14 gaps, in this order: `lane`, `area`, `problem`, `signal`, `process`, `criteria`, `choices`, `frozen_interface`, `placeholders` (item 102's text for 5 markers: its count line, a line end and its marker line), `gate_anchor`, `gate_result`, `gate_lines`, `gate_cases` and `adversarial`. The owners are `owner`, `pm` and `prep`. `lines_over` and `cases_over` are `met: null`; every other part is met. Once a person writes `Lane: mechanical` and an `Area:` line in place of the first marker, the gaps are `problem`, `signal`, `process`, `criteria`, `placeholders`, `gate_anchor`, `gate_result` and `gate_lines`.

### The text view

On stdout, on exit 0, two lines:

```text
shipmaster item new: wrote <file> in <project>
Next: fill it in, then run shipmaster item check <quoted project> <id> to see what it still needs
```

`<file>` is `docs/items/item-<id>-<slug>.md`. `<project>` is the project's canonical path, its control characters dropped. `<quoted project>` is the same through `pending_shell_quote`: as it is when it holds only `a` to `z`, `A` to `Z`, `0` to `9` and `_-./=:,+@%`, else in single quotes with each `'` written `'\''`.

### Docs (the GREEN's edits)

- `docs/specs/spec-04-cli.md`:
  - a bullet for `shipmaster item new` after the one of `shipmaster item check`, with its arguments, the title, the template's purpose (the headings that hold a part of the card, not every heading of an item), what it writes, the text view, the document, the exits, the codes in their order and the usage line;
  - the golden files sentence gains `shipmaster-item-new` v1 (item 105);
  - the sentence of the commands that print one document under `--json` gains `shipmaster item new`;
  - "What shipmaster writes" gains a line before the one of `<G>`: "In `<P>`, only on `shipmaster item new`: `docs` and `docs/items` when they are missing, and the new item file `docs/items/item-<id>-<slug>.md`, never over an entry that is there (item 105)."
- `docs/specs/spec-05-queue-and-limits.md`: the list of commands that refuse inside an agent session gains `shipmaster item new` (item 105); in "The ready card", after the sentence of item 103: "`shipmaster item new <project> <id> <slug>` writes a new file in the house form, whose gaps are the parts a person still writes (item 105)."
- `README.md`: a line for `shipmaster item new` in Commands, after `shipmaster item check`, and the command in the sentence on `--json`.
- `docs/adr/adr-013.md`: the line "Implementation at main" names item 105 as built, and items 106, 107 and 112 to 114 as files with a title only; in section 3, the proposal "`item new` takes the id" ends with "Taken as proposed on 2026-12-21 by the orchestrating session, under Victor's standing delegation for the orq items (item 105); a later item can change it."
- The golden folder's README is the RED's (Process).

## Frozen interface

The command line, its texts, its exits, the new file's bytes and the document are frozen. So are the Rust names that the tests call:

```rust
// shipmaster_core::refusal_code, after ITEM_FILE_AMBIGUOUS
pub const ITEM_IN_AGENT_SESSION: &str = "item_in_agent_session";
pub const ITEM_ID_TAKEN: &str = "item_id_taken";
pub const ITEM_WRITE_FAILED: &str = "item_write_failed";
// shipmaster_core::RefusalCode gains ItemInAgentSession, ItemIdTaken and ItemWriteFailed,
// in this order at the end of ALL (28 codes).
```

The usage line, on stderr, exit 2; under `--json` the `shipmaster-error` document with `command` `item new` and `code` `usage` on stdout:

```text
shipmaster: usage: shipmaster item new <project> <id> <slug> [--json]
```

The refusals, on stderr in three lines, exit 1; under `--json` the `shipmaster-error` document with `command` `item new`, `by` `shipmaster`, and these codes and `args`. `<path>` is the project as typed, `<id>` the id and `<file>` `docs/items/item-<id>-<slug>.md`.

```text
shipmaster refused: shipmaster item new does not run inside an agent session that shipmaster started
Why: SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never writes a card for a person
Next: run shipmaster item new from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item new again

shipmaster refused: project <path> is not a folder
Why: shipmaster item new writes the item file in the project's folder
Next: give the path of the project's folder, as for shipmaster run

shipmaster refused: item <id> already has an item file in <path>: <files>
Why: shipmaster item new never overwrites a file, and an id must name one file in docs/items
Next: edit that file, or give an id that has no file in docs/items

shipmaster refused: shipmaster item new cannot write <file> in <path>
Why: <reason>
Next: fix what the Why line says, then run shipmaster item new again
```

| Code | `args` |
|---|---|
| `item_in_agent_session` | `{}` |
| `project_not_found` | `{"path"}` |
| `item_id_taken` | `{"path", "item", "files"}`, `files` being the entries `docs/items/<name>`, sorted, joined with `, ` |
| `item_write_failed` | `{"path", "file"}` |

The `<reason>` of `item_write_failed` is one of `docs/items is not a folder inside the project's folder`, or `creating docs/items failed: `, `listing docs/items failed: `, `creating the file failed: ` or `writing the file failed: ` followed by the operating system's words. The tests check those words by prefix only.

An argument that is not UTF-8 gets today's refusal `argument_not_utf8` (exit 1) with `command` `item new`, or the usage line of `item new` when it starts with `-` (choice 12).

The document `shipmaster-item-new`, version 1, on stdout under `--json` on exit 0, stderr empty, keys sorted and pretty as every v1 document:

| Key | Type | Meaning |
|---|---|---|
| `schema`, `version` | `"shipmaster-item-new"`, `1` | |
| `project` | string | the project's canonical path |
| `item` | string | the id |
| `file` | string | `docs/items/item-<id>-<slug>.md` |
| `title` | string | the title written |
| `check_command` | string | the command of the `Next:` line, quoted as there |
| `text` | string | the first line of the text view |

Facts that keep the RED right:
- Names that exist only once the RED's stubs are there: the three `refusal_code` constants. Everything else is the GREEN's choice behind the command line (in the prototype: `item_template`, `item_title`, `is_item_slug` and `item_new_session_refusal` in the core, `ItemFiles::create` and `NewFileError` in the item-files adapter, `item::new`, `item::is_slug` and `ItemNew` in the app, `json::item_new_document`, `SessionCommand::ItemNew`, and `ITEM_NEW_SCHEMA` and `ITEM_NEW_VERSION`). The entry layer reaches the core through the app only (arch test `app_surface.rs`), so the CLI checks the slug through the app.
- On main, `shipmaster item new ...` gives item 103's usage line, exit 2 (fact 1). Each case fails on an exit code or a usage line of its own, not on a missing name.
- The CLI tests build their fixtures with `crates/shipmaster-cli/tests/fixtures/run_support.rs` (`#[path = "fixtures/run_support.rs"] mod support;` and `include!("fixtures/me.rs")` for `me!()` and `json_name!()`). `Case::new` makes a canonical root under `CARGO_TARGET_TMPDIR` with `project with spaces`, `home` and `bin`; `clean_command` removes `GIT_*`, `ORQ_SESSION` and `SHIPMASTER_SESSION`, sets `HOME`, and refuses a working folder that is not strictly inside the root, so the cases run the program from `c.home`, with `PATH` set to the empty `bin`. Case 10 makes its repository with `Case::init`, which runs the real git itself; the program runs no git.
- The golden rules (`crates/shipmaster-cli/tests/fixtures/json-v1/README.md`): only a behavior item's RED edits a golden file, by hand; the GREEN never does. The RED adds `shipmaster-item-new.json` (`serde_json`'s pretty form, sorted keys, a line end at the end), whose `project` is `<root>/project with spaces` and whose `check_command` is `shipmaster item check '<root>/project with spaces' 160`, since the folder holds a space. The README gains one sentence after the one on `shipmaster-item-check.json`: "`shipmaster-item-new.json` is what `shipmaster item new <project> <id> <slug> --json` prints, version 1, for the fixed input of `crates/shipmaster-cli/tests/item_new.rs`: item 160 with the slug `a-person-starts-a-card`, in a folder with no `docs` (item 105)."
- The test of the template's bytes holds the template in a function of its own, `template(id, title)`, with the same 38 lines as "The new file".
- A folder that may not be written is made with mode `0o555` and given back `0o755` before the case ends, so the case folder can be removed; the cases run as a user who is not root. The snapshot of the case folder does not go into a folder that may not be read.
- Case 12 passes at RED: the RED adds the file and the name in one commit. It is a control changed in place.

Unchanged: every other command, line, exit code and key; `item check`'s usage line, refusals and document; `shipmaster status`; item 102's reader and codes.

## Acceptance criteria (countable)

The cases are 1 to 12, in the order of the files. Cases 1 and 12 are locked cases changed in place. The others are new.

In `crates/shipmaster-core/tests/refusal_kinds.rs` (changed in place):

1. `every_kind_has_its_frozen_name`: the three new codes after `item_file_ambiguous`, and 28 kinds. Fails at RED: 25 kinds.

In `crates/shipmaster-cli/tests/item_new.rs` (new):

2. `the_json_document_matches_its_golden_file`: item 160, slug `a-person-starts-a-card`, in a folder with no `docs`, byte for byte after `<root>`; the file is there. Fails at RED: exit 2.
3. `the_new_file_is_the_template_of_the_house_form`: four ids and slugs (`160`, `a_1` with `x`, `7` with `9-lives`, `8` with a slug of 60 characters): the file's bytes, `file`, `title` and `item`. Fails at RED.
4. `item_check_lists_exactly_the_gaps_the_template_leaves`: `item new`, then `item check --json`: the 14 gaps, the owners, `met` of every part, the text of `placeholders`, `lane` and `source` null, the last line; with `Lane: mechanical` and `Area: docs` written in place of the first marker, the 8 gaps; the slugs `item-161` and `162` add `title_is_id` first. Fails at RED.
5. `the_text_view_names_the_file_and_the_check_to_run`: three folders (`project with spaces`, `it's here`, `prøject ✓`) given as relative paths: the two lines, quoted; the document's `project`, `check_command` and `text`; a link to the project gives the canonical `project` and writes in the target. Fails at RED.
6. `an_id_that_has_a_file_is_refused_and_nothing_is_written`: six entries named `item-160-*.md` (the same name, a title-only file, a link that leads nowhere, a folder, a link to a folder, an empty file), each in text and JSON, and two files at once with the path as typed: `item_id_taken`, and no change under the case folder; then `item-1600-x.md` and `item-16.md` do not take the ids `16` and `1`, which are written. Fails at RED: exit 2.
7. `a_project_that_is_not_a_folder_is_refused`: a missing folder, a file, a link that leads nowhere and a relative missing path, each in text and JSON: `project_not_found`, nothing written. Fails at RED.
8. `a_call_in_another_form_gets_the_usage_line`: 21 forms (below), each in text and with `--json`; an argument `-\xff`: usage; a slug that is not UTF-8: `argument_not_utf8` with `command` `item new`; nothing written; `--json` before `new` and twice, with an id of 40 and a slug of 60 characters: written. Fails at RED: the usage line of `item check`.
9. `inside_an_agent_session_it_refuses_before_it_reads_or_writes`: five settings of the two variables (each set, each empty, both), each with a project, a missing folder and a taken id, in text and JSON: `item_in_agent_session`; a call with too few words is still usage; nothing written. Fails at RED.
10. `it_writes_the_one_file_and_never_commits`: in a folder with no `docs` and no git: exactly `docs`, `docs/items` and the file are new, and no `.git`; in a git checkout with a commit: the file is the one new path, `HEAD` and the index's bytes do not change, and `git status --porcelain` lists only the file as untracked. Fails at RED.
11. `a_folder_it_cannot_write_is_refused_and_leaves_nothing`: `docs/items` a link to a folder outside, then a file: `item_write_failed` with `docs/items is not a folder inside the project's folder`, in text and JSON; `docs` that may not be written (no `docs/items`), then `docs/items` that may not be written: the prefixes `creating docs/items failed: ` and `creating the file failed: `; nothing written, and the outside folder stays empty. Fails at RED.

In `crates/shipmaster-cli/tests/json_names.rs` (changed in place):

12. `the_golden_files_are_the_shipmaster_documents_named_for_their_schema`: the list gains `shipmaster-item-new.json`, after `shipmaster-item-check.json`. Passes at RED (fact 1).

### The rows

- Case 8's forms: `item new`; `item new <p>`; `item new <p> 160`; `item new <p> 160 <slug> extra`; ids `9-01`, `Item160`, `_160` and 41 letters; slugs `` (empty), `A-person`, `a_person`, `a--person`, `a-`, `a.md`, `a/b`, `a b`, `pérson` and 61 letters; flags `--bogus`, `--json=1` and `-a` as the slug. With `--json` added, each gives the usage document.
- Case 9's settings: `SHIPMASTER_SESSION=160`, `SHIPMASTER_SESSION=` (empty), `ORQ_SESSION=160`, `ORQ_SESSION=` and both set to `1`.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 1 and 2). Only cases 1 and 12 of the older files changed, each in place. Near this item, and as they are: item 103's `item_check.rs` (its usage case keeps `item` alone and `item show` on the usage line of `item check`), item 104's `item_check_main.rs`, `status_ready.rs`, `json_snapshots.rs`, `argv_utf8.rs`, `json_errors.rs` and `session_guard_names.rs` of the CLI; `ready_card.rs` of the core and `item_files.rs` and `item_ready.rs` of the item-files adapter; the arch tests (`app_surface.rs`, `entry_layer.rs`, `refusal_kinds.rs`).

| Boundary | Cases |
|---|---|
| Each code, and the golden files | 1, 2, 12 |
| The template's bytes, and the title from the slug | 3 |
| The gaps the template leaves, behavior and mechanical, and a title that is the id | 4 |
| The text view, quoting, a link to the project | 2, 5 |
| An id taken by an entry of any kind, and ids that only start alike | 6 |
| A project that is not a folder | 7 |
| Usage, and an argument that is not UTF-8 | 8 |
| Inside a session, before any read | 9 |
| The one file, the folders, no commit | 10 |
| A folder that cannot be written, or that leads outside | 11 |

## Limits and open points for later items (not tested here)

- L1: the id is looked for in the checkout only (choice 1). In a checkout on a branch that does not have the id's file of `main`, `item new` writes a second file; `item check` refuses the id with `item_file_ambiguous` once both meet (fact 6). Pull `main` before `item new`.
- L2: the new file is untracked: `item check` says `not_on_main` until a PR lands it (fact 5; item 114 lands a card).
- L3: a `docs` or a `docs/items` that is a link to a folder inside the project is followed. The document says `docs/items/<name>`, while `item check` names the file at the link's target: `real/item-8-inside-link.md` for a `docs/items` that links to `real`, and `items/item-1-x.md` for a `docs` that links to `.` (run).
- L4: two calls with the same id and different slugs at the same moment can both write, since the listing and the create are two steps; `create_new` keeps only the same name from being written twice. `item check` then refuses the id as ambiguous.
- L5: the session guard cannot tell a person from a program that the person runs (ADR-013, section 3).
- L6: the title is the slug's words. A person rewrites it in the user's words; nothing checks that (ADR-013: jargon is a matter for a review).
- L7: the paths in the refusals are printed as typed; a line end becomes a space, as for item 103 (L4 there).
- L8: the file's mode follows the umask, and the folder that holds it is not synced.
- L9: a project whose canonical path holds a control character, such as a line end, is written in. The text view and `check_command` drop that character, as the texts of `shipmaster start` do, so the printed command then names another path; the document's `project` keeps the path as it is (run).

## Pre-RED gate

- Anchor: aa120c2
- Result: passed
- Cases: 12
- Product lines: 388

## Expected size

12 cases: 10 new and 2 changed in place, of which case 12 is a control. The cap is 24. At RED, 11 fail.

Product lines, measured against main at aa120c2, without tests and docs: 388 added and 14 removed. The core has 104 (`item_new.rs` 84, `lib.rs` 20), the item-files adapter 101 (`new_file.rs` 99, `lib.rs` 2), the app 137 (`item.rs` 120, `json.rs` 14, `rules.rs` 3) and the CLI 46 (`item.rs` 38, `argv.rs` 8). The RED's stubs are 6 of them. At the factor 1.36 that is 527 expected lines. Tests: 829 lines in one new file, 5 added and 1 removed in two older ones, 10 lines of the golden file and one changed line of its README. Docs: 10 added and 7 removed lines in four files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the folders become an item of their own: this item writes only in a `docs/items` that is there, and refuses a missing one with `item_write_failed` (cases 1 to 9 and 12, with the golden's input given a `docs/items`); the next one makes `docs` and `docs/items` and refuses a link that leads outside (cases 10 and 11).

## For the desktop app

> New: `shipmaster item new <project> <id> <slug> --json` prints `shipmaster-item-new` v1: `project`, `item`, `file`, `title`, `check_command` and `text`. Pass the project's `path` from `shipmaster status`. Ask the person for the id and a slug (1 to 60 of `a` to `z` and `0` to `9`, words joined by one `-`); there is no next id. Then call `shipmaster item check <project> <id> --json` to show what the card still needs. The command refuses inside an agent session (`item_in_agent_session`), a path that is not a folder (`project_not_found`), an id that has an entry in `docs/items` (`item_id_taken`, with `files`), and a folder it cannot write (`item_write_failed`, with `file`). These differ from the draft of 2026-12-12: no `--title`, `--lane`, `ready` or `rev`; the title comes from the slug; the key `check_command` and the code `item_in_agent_session` are new.
