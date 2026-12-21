# Item 103: A person sees what an item still needs before its RED

Lane: behavior
Area: app, card, cli, json, refusal, status
Branch: item/103-item-check

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- A new command, `shipmaster item check <project> <id> [--json]`, lists every part of the ready card of one item file (ADR-013, item 102): its code, who fills it, the field of a later `shipmaster item set` that fills it, whether it is met, and the text of the gap. It reads the file in the project's checkout only. Whether the file is on `main` is item 104's.
- Each item of `shipmaster status --json` gains two keys: `ready`, the same ready card, and `source`, the card's `- Source:` bullet.
- The judge of `criteria_numbering` takes linear time. Today a file with 100,000 criterion lines takes about 28 s in a debug build (fact 6).

Order: after item 102, which is on main. ADR-013 says nothing else comes before item 103. No mechanical pre-item is needed. Item 104 comes next and adds the keys of `main` to the same document.

Status: draft by Claude, 2026-12-20. The pre-RED gate ran the same day in a scratch clone of main at 4ae0f2c: the RED, then the GREEN, with every case as below. "Run" below means that gate, on macOS only, with real git and no agent, `gh` or `shipcraft` (the command calls none). "Read" means read in the code, not run. The built program was driven on the 133 item files of main and on a project in no queue file (facts 4 and 5). Another session reviewed this file and its prototype the same day: it ran the RED of the prototype on main again (the same 15 failures), drove the built program on the 133 item files of main and on broken, linked and unreadable files, and corrected sentences that were not true (fact 15). No case, text, exit or key changed.
- choice 1: `<project>` is the path of the project's folder only, as for `shipmaster run`. It is not the project's name in a queue file. This answers ADR-013's open question (b) as recommended: the orchestrating session took it on 2026-12-20, under Victor's standing delegation for the orq items. So the command also works for a project in no queue file, and no queue file is read. The name can be added later without a change to this document.
- choice 2: a file that cannot be read is not a refusal. The check ran, so it exits 0, with the one gap `unread` and the reason in `item_file_error`, as `shipmaster status` shows it (item 102, L10). Only three things refuse: a path that is not a folder, no item file for the id, and more than one.
- choice 3: `met` has three values. It is `null` when the part does not apply (a part of the behavior lane on a mechanical item), or was not judged: every part but `unread` of a file that cannot be read; `problem` and `signal` without a `## Discovery card` section (item 102, L8); `title_too_long` and `title_is_id` without the `# Item <id>: ` prefix; `lines_over` without a product line count; `cases_over` without a case count. A gap always has `met: false`, and `met: false` always has a gap.
- choice 4: the document keeps to what ADR-013 names, plus what a reader needs to show it: `item_file_error`, `title`, `lane`, `source` and `record`. These keys of the draft of 2026-12-12 are left out: `branch`, `areas`, `card`, and each requirement's `text` and `args`. A later item can add them, since a v1 document only gains keys.
- choice 5: `ready` is one object, the same in `shipmaster-status` and `shipmaster-item-check`: `complete`, `gaps` (the codes), `owners` (the owners of the gaps, each once, sorted) and `text` (item 102's text of the card).
- choice 6: the field of `item set` for each part is fixed in the core (`ReadyGap::field`), from the decision of 2026-12-12: the three title parts give `title`, `section` and `problem` give `problem`, `signal` gives `success_signal`, `criteria` and `criteria_numbering` give `criteria`, and every part of the preparation gives none.
- choice 7: the text view is one line per gap, `<code> (<owner>): <text>`, then one line that sums up. The text of `placeholders` holds a line end and a marker (item 102's locked case 3), so it takes two lines there. For `unread`, the line adds `: ` and the reason.
- choice 8: the line that sums up says `is not ready` or `has every part of the ready card`. It does not say "ready" alone: item 104 adds `main`.
- choice 9: the arguments of a refusal name the folder under `path`, as typed, and never under `project`, which means a project's name in a queue file (the audit of 2026-12-17). On main, `path` already names a folder (`answer_checkout_dirty`, item 145). The texts print the path as typed, too. In both, a line end becomes a space, as item 082 folds every part and every value of a refusal (L4).
- choice 10: the id must be an item id by item 024's rule. A path to an item file, which `shipmaster run` takes, is a usage error here.
- choice 11: the command reads, so it runs inside an agent session, as `shipmaster status` does. It never writes, takes no lock and calls no git.
- choice 12: `status` judges each item's file in the project's checkout, with the limits of the core, in every project, gated or not, and with no git. `card` and `card_gate` do not change.
- choice 13: `criteria_numbering` counts each number in one pass and names the numbers in a second one. Its text and its order stay those of item 102.

Sources: ADR-013 (sections 1, 2 and "JSON documents", open question b); item 102; the audit of 2026-12-17 of items 103 and 104; the decisions of 2026-12-12 on the owner, the field and the source; items 082, 085, 098, 117 and 124 (the error document, the golden files, the status keys, a new document, the names); `docs/specs/spec-04-cli.md` and `spec-05-queue-and-limits.md`.

## Discovery card

- Problem:
  - Since item 102, Shipmaster knows which parts of an item file are missing, but no command shows them. A person or the desktop app sees only item 052's five gaps.
  - The judge of repeated criterion numbers is quadratic, and `status` will now run it for every item.
- Success signal:
  - For any item file of any project folder, `shipmaster item check <project> <id>` lists each missing part, who fills it and its text, and exits 0. Its `--json` document lists all 23 parts.
  - `shipmaster status --json` shows the same `ready` object for each item, so the app can mark the cards on the board without one call for each item.
- Out of this item:
  - the file at `main`, the anchor, the file's revision, `state` and `blocked_by` (item 104);
  - the project's name from a queue file (choice 1);
  - writing anything: `item new`, `ready`, `unready`, `set` and `land` (items 105, 106, 113, 112 and 114);
  - a queue that waits on the ready card (item 108);
  - any change of the text view of `shipmaster status`, or of item 052's gate.
- Process:
  - RED stubs: `GapOwner::code` gives `""` and `ReadyGap::field` gives `None` in `crates/shipmaster-core/src/ready.rs`, and the three constants `PROJECT_NOT_FOUND`, `ITEM_FILE_MISSING` and `ITEM_FILE_AMBIGUOUS` in `refusal_code` (`crates/shipmaster-core/src/lib.rs`). Nothing else: no `RefusalCode` variant, no app module, no CLI arm.
  - The RED adds the golden file `shipmaster-item-check.json`, edits `shipmaster-status.json` and the golden folder's README by hand, and commits them with the tests, the stubs and the lock.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: at the RED commit, `shipmaster item check` prints the usage line of `run` and exits 2, since the program has no `item` command. The whole workspace had 1,826 passes and 15 failures: the 13 new cases and two cases changed in place (3 and 15), each by its own assertion (exit 2 where 0 or 1 is expected, the usage line of `run`, no `ready` key, `field` giving `None`, the judge past 5 s, 22 kinds). Case 16 passes at RED (it is a control). In an earlier draft of the RED, the eleven CLI cases failed on the guard of fact 12 instead, and case 14 called `item check` before it read the status keys; both were corrected, and the counts above are from the corrected RED.
2. Run: at the GREEN commit, the whole workspace passed (1,841 tests), with no older test file edited but cases 3, 15 and 16. The test files and golden files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed at both commits. With this file in place of item 103's, the tests of the item-files adapter passed, item 102's case 22 among them, and the built program gave it the one gap `adversarial`.
3. Read: `ItemFiles::load` gives `NotFound` when `docs/items` is missing or has no file for the id, `Ambiguous` with the sorted paths, and `Unreadable { path, detail }` for a read error, a file that is not UTF-8, a header line that the reader refuses, and a `docs/items` that cannot be listed (then `path` is `docs/items`). `ItemError` is `#[non_exhaustive]`: in the gate, a `match` with no arm for other kinds did not compile.
4. Run, with the GREEN: on the 133 item files of main, every call exited 0 with and without `--json`, with nothing on stderr. None was unread, none complete, none has a source. The last line of the text view was the document's `text` each time. For each file, the parts with `met: false` were exactly `ready.gaps`, in order. The gaps: `gate`, `gate_anchor`, `gate_result` and `gate_lines` 132 each (item 102 has a record), `adversarial` 126, `gate_cases` 125, `title_too_long` 88, `lane` 73, `area` 33, `process` 20, `section` and `criteria` 16, `choices` 13, `frozen_interface` 12, and `criteria_numbering` 3. `met` was `null` for `lines_over` and `cases_over` 132 times, for `problem` and `signal` 16 times, and for the five parts of the behavior lane 7 times. The 266 calls took 3.5 s.
5. Run, with the GREEN: a project in no queue file, a folder with a space in its name and no git, given as a relative path from another folder, with a `HOME` that has no `.shipmaster`. It exited 0, `project` was the canonical path, `- Result: PASSED` was read as `passed`, and 736 product lines gave `lines_over` with the text `736 product lines x 1.36 = 1000.96, over 1000; split the item`. With `SHIPMASTER_SESSION=1` the output was the same. `HOME` stayed empty. A missing id, a folder that does not exist (also under `--json`), a bad id and `shipmaster item` alone gave exits 1, 1, 2 and 2, each run with no pipe.
6. Run: the arm of item 102 in a debug build of the tests: 20,000 distinct numbers in 1.0 s, 50,000 in 6.5 s, 100,000 in 27.6 s; the same counts with each number written twice took 1.4 s, 8.7 s and 34.9 s. With the GREEN, case 2 (200,000 numbers in each of two forms, and a short list) ran in 0.32 s. Its limit is 5 s for each form.
7. Read: `shipmaster status` writes the load error of an item as `<path>: <detail>` (`item_file_error` in `crates/shipmaster-core/src/status.rs`). The check uses the same form.
8. Read: `argv::decode` knows `--json` for `report`, `status`, `pending` and `answer` only, and reads only the first word as the command. So the RED's case 10 fails at RED on the UTF-8 row too, and the GREEN adds `item` there.
9. Read: the status golden's items 901 to 905 are each `# Item <id>: w`, `Lane: mechanical` and `Area: cli`, with no other line. Their ready card has the gaps `section`, `process`, `criteria`, `gate`, `gate_anchor`, `gate_result` and `gate_lines`, and no source.
10. Run: the GREEN added 392 product lines and removed 12, of which the RED's stubs are 16 added. At the factor 1.36 of ADR-013 that is 533 expected lines.
11. Read: item 102's locked case 3 fixes the text of `placeholders` as the count line, a line end, and the line of a marker. So a JSON string of it holds `\n`.
12. Run: `Case::clean_command` refuses a working folder that is the case's root itself (`process escaped test folder`). The cases run the program from `c.home`.
13. Run, with the GREEN: in a queue file whose project folder is not a git checkout, `status` gave each item `ready` with the one gap `unread`, `item_file_error` `null` and `source` `null`, and the reason in the project's `problem` (`git rev-parse failed: ...`). `item check` on the same folder read the file and judged it (fact 5).
14. Read: the GREEN adds `ITEM_CHECK_SCHEMA` and `ITEM_CHECK_VERSION` to the core, beside the other schema constants, and `refusal_arg::FILES` (`"files"`) beside the other keys of `args`. No test names these constants, so they are the GREEN's choice; the app's `json_names.rs`, which lists the other schema constants, does not change.
15. Run, with the GREEN, by the review: `shipmaster status` and `status --json` on a queue file with a gated project, an ungated one and a folder with no git. The text view was the same bytes as main's, and the document too once `ready` and `source` were taken out of each item. Nothing was written beside the queue file or in the projects. An item file with CRLF line ends was judged as with LF. One with a byte order mark, an empty one and one the program may not read gave `unread` with the reason. A `docs/items` that is a file or may not be listed gave `unread` with `file` `docs/items` (L2). An item file that is a link names the link's target in `file`, and an absolute path when the target is outside the project (L9). 300,000 criterion lines, 100,000 numbers written twice and 200,000 fill markers each took under 1 s.

## Behavior

### The command

`shipmaster item check <project> <id> [--json]`:
- `<project>` is a folder path, absolute or relative to the working folder, links followed. A path that does not name a folder is refused.
- `<id>` is an item id: 1 to 40 of `a` to `z`, `0` to `9` and `_`, the first not `_`. Anything else is a usage error.
- `--json` may stand anywhere after `item`, once or more. Any other argument that starts with `-` is a usage error. So is a call with no `check`, another word in its place, or another number of words.
- It loads `docs/items/item-<id>-*.md` with the reader of item 102 and judges it with `ReadyCard::judge` and `ReadyLimits::default()`.
- It reads no queue file, no journal and no git, takes no lock and writes nothing. It runs with `SHIPMASTER_SESSION` or `ORQ_SESSION` set, with the same output.
- Exit 0 whenever the check ran, ready or not; 1 on a refusal; 2 for usage.

### The parts

The 23 parts of `ReadyGap::ALL`, in that order. For each:
- `applies` is `false` only for a part of the behavior lane (`choices`, `frozen_interface`, `gate_cases`, `cases_over`, `adversarial`) on a mechanical item. A file with no `Lane:` line is judged as a behavior item, as item 102 judges it: `lane` is `null`, and the five parts apply. For a file that cannot be read, every part applies.
- `met` follows choice 3: `false` when the card has the gap, `null` when the part does not apply or was not judged, else `true`.
- `gap` is the gap's text when `met` is `false`, else `null`.

### The text view

On stdout, one line per gap, in the order of the card: `<code> (<owner>): <text>`. For `unread` the text is `the item file cannot be read: <item_file_error>`. Then the last line:
- with no gap: `shipmaster item check: item <id> has every part of the ready card in <file>`;
- else: `shipmaster item check: item <id> is not ready: <n> gaps in <file>`, and `1 gap` for one.

`<file>` is the file as the reader names it (`ItemSpec::path`): its path relative to the project, with `/`, after links are followed. So a link under `docs/items` gives its target, and a target outside the project gives an absolute path (L9). A `docs/items` that cannot be listed gives `docs/items` (L2).

### `shipmaster status --json`

Each item of `projects[].items[]` gains:
- `ready`: the object of choice 5, judged on the checkout's file. An item whose file is not loaded has `{"complete": false, "gaps": ["unread"], "owners": ["prep"], "text": "the item file cannot be read"}`. The reason is in its `item_file_error`, or, when `status` cannot read the project at all, in the project's `problem`, and then `item_file_error` is `null` (fact 13).
- `source`: `{"url", "label"}` or `null`.

Nothing else of the document or of the text view changes.

### The judge of repeated numbers

Same result as item 102 for every list: each number written twice or more, named once, in the order of its first line, joined with `, `. Its time grows in line with the number of criterion lines.

### Docs (the GREEN's edits)

- `docs/specs/spec-04-cli.md`:
  - a bullet for `shipmaster item check` before `shipmaster doctor`, with its arguments, what it reads, the text view, the document, the exits, the codes and the usage line;
  - the golden files sentence gains `shipmaster-item-check` v1 (item 103);
  - the sentence of the commands that print one document under `--json` gains `shipmaster item check`;
  - the `--json` bullet of `shipmaster status` gains `ready` and `source` for each item.
- `docs/specs/spec-05-queue-and-limits.md`: in "The ready card", "Nothing waits on the ready card yet, and no command shows it" becomes "Nothing waits on the ready card yet. `shipmaster item check <project> <id>` shows it for one item, and `shipmaster status --json` for each item, from the file in the project's checkout (item 103)."
- `README.md`: a line for `shipmaster item check` in Commands, before `shipmaster report`, and the command in the sentence on `--json`.
- `docs/adr/adr-013.md`: the line "Implementation at main" says that items 102 and 103 are built, and open question (b) says who answered it, and when.
- The golden folder's README is the RED's (Process).

## Frozen interface

The command line, its texts, its exits and both documents are frozen. So are the Rust names that the tests call:

```rust
// shipmaster_core::ready, new methods
impl GapOwner {
    /// "owner", "pm" or "prep".
    pub fn code(self) -> &'static str;
}
impl ReadyGap {
    /// The field of a later `shipmaster item set` that fills the part (choice 6).
    pub fn field(self) -> Option<&'static str>;
}
// shipmaster_core::refusal_code, after EVENTS_UNREADABLE
pub const PROJECT_NOT_FOUND: &str = "project_not_found";
pub const ITEM_FILE_MISSING: &str = "item_file_missing";
pub const ITEM_FILE_AMBIGUOUS: &str = "item_file_ambiguous";
// shipmaster_core::RefusalCode gains ProjectNotFound, ItemFileMissing and ItemFileAmbiguous,
// in this order at the end of ALL (25 codes).
```

The usage line, on stderr, exit 2; under `--json` the `shipmaster-error` document with `command` `item check` and `code` `usage` on stdout:

```text
shipmaster: usage: shipmaster item check <project> <id> [--json]
```

The refusals, on stderr in three lines, exit 1; under `--json` the `shipmaster-error` document with `command` `item check`, `by` `shipmaster`, and these codes and `args`. `<path>` is the project as typed and `<id>` the id.

```text
shipmaster refused: project <path> is not a folder
Why: shipmaster item check reads the item file in the project's folder
Next: give the path of the project's folder, as for shipmaster run

shipmaster refused: item <id> has no item file in <path>
Why: shipmaster item check reads docs/items/item-<id>-*.md in the project's folder, and there is none
Next: write that file, or give the id of an item that has one

shipmaster refused: item <id> has more than one item file in <path>: <files>
Why: an id must name one file in docs/items
Next: keep one file docs/items/item-<id>-*.md and rename or remove the others
```

| Code | `args` |
|---|---|
| `project_not_found` | `{"path"}` |
| `item_file_missing` | `{"path", "item"}` |
| `item_file_ambiguous` | `{"path", "item", "files"}`, `files` being the paths relative to the project, sorted, joined with `, ` |

An argument that is not UTF-8 gets today's refusal `argument_not_utf8` (exit 1) with `command` `item check`, or the usage line when it starts with `-`.

The document `shipmaster-item-check`, version 1, on stdout under `--json` on exit 0, stderr empty, keys sorted and pretty as every v1 document:

| Key | Type | Meaning |
|---|---|---|
| `schema`, `version` | `"shipmaster-item-check"`, `1` | |
| `project` | string | the project's canonical path |
| `item` | string | the id |
| `file` | string | the item file, relative to the project, as `<file>` of the text view: after links are followed, absolute when a link leads outside the project (L9), `docs/items` when that folder cannot be listed (L2) |
| `item_file_error` | string or null | why the file cannot be read, `<path>: <detail>` |
| `title` | string or null | `ItemSpec::title`, as `shipmaster status` shows it; `null` when the file cannot be read |
| `lane` | `"behavior"`, `"mechanical"` or null | `null` without a `Lane:` line, or when the file cannot be read |
| `source` | object or null | `{"url": string, "label": string or null}` |
| `ready` | object | choice 5 |
| `record` | object | `anchor`, `result`, `cases`, `product_lines`, `adversarial` as read (each may be null), `weighted_hundredths` (product lines times 136, or null), and the limits `case_limit` 24, `line_limit` 1000 and `overrun_percent` 136 |
| `requirements` | array of 23 | `{"applies", "code", "field", "gap", "met", "owner"}`; `field` is a string or null, `met` true, false or null, `gap` a string or null |
| `text` | string | the last line of the text view |

The status keys, in each `projects[].items[]`: `ready` (the same object as the document's) and `source` (the same value).

Facts that keep the RED right:
- Names that exist only once the RED's stubs are there: `GapOwner::code`, `ReadyGap::field` and the three `refusal_code` constants. Everything else the GREEN adds behind the command line; no test calls it.
- No refusal of this item comes from a port. Where a port's `ToolError::Failed { what, .. }` becomes a refusal elsewhere, its `what` is the call, and the refusal adds ` failed` (`tool_refusal` in the core). No text here has it.
- No text of this item goes through `pending_shell_quote`: none names a command with a path or an id. Paths are printed as typed, but for a line end, which becomes a space (L4), and the folder of `Case` holds a space (`project with spaces`). The golden comparison replaces only the case's root with `<root>`.
- The CLI tests build their fixtures with `crates/shipmaster-cli/tests/fixtures/run_support.rs`: `#[path = "fixtures/run_support.rs"] mod support;` and `include!("fixtures/me.rs")` for `me!()` and `json_name!()`. `Case::new` makes a canonical root under `CARGO_TARGET_TMPDIR` with `project with spaces`, `home`, `bin` and `tools`. `clean_command` removes `GIT_*`, `ORQ_SESSION` and `SHIPMASTER_SESSION`, sets `HOME`, and refuses a working folder that is not strictly inside the root (fact 12). `item check` needs no git, so the item cases do not run `git init`; case 14 does, for `status`.
- The golden rules (`crates/shipmaster-cli/tests/fixtures/json-v1/README.md`): only a behavior item's RED edits a golden file, by hand; the GREEN never does. The RED adds `shipmaster-item-check.json` (`serde_json`'s pretty form, sorted keys, a line end at the end) and adds the two keys to each item of `shipmaster-status.json`, nothing else. On a failure the test writes `<schema>.seen.json` to the target's temporary folder. The README gains one sentence after the one on the watch files: "`shipmaster-item-check.json` is what `shipmaster item check <project> <id> --json` prints, version 1, for the fixed input of `crates/shipmaster-cli/tests/item_check.rs`: a draft card with eleven gaps (item 103)."
- `ReadyGap::Lane` and the enum `Lane` share a name. A test with `use ReadyGap::*` and `use shipmaster_core::*` adds `use shipmaster_core::Lane;`, or it does not compile.
- Case 2 runs the judge in a thread of its own and waits with `recv_timeout`, so at RED it fails at 5 s. The slow thread then runs on until the test binary ends; the file has one other case, so that is soon.
- Case 14 checks the status keys before it calls `item check`, so at RED it fails on the missing `ready`, not on the missing command.
- Case 16 passes at RED: the RED adds the file and the name in one commit. It is a control changed in place.
- The text of `placeholders` holds `\n` (fact 11). The text view prints it as two lines.

Unchanged: every other command, line, exit code and key; the text view of `shipmaster status`; item 052's gate and texts; item 102's codes, texts and order.

## Acceptance criteria (countable)

The cases are 1 to 16, in the order of the files. Cases 3, 15 and 16 are locked cases changed in place. The others are new.

In `crates/shipmaster-core/tests/ready_parts.rs` (new):

1. `every_part_names_its_owner_and_the_field_that_fills_it`: the 23 parts with their field (choice 6), and the three owner codes. Fails at RED: `field` gives `None`.
2. `criterion_numbers_are_judged_in_linear_time`: 200,000 distinct numbers give no gap; 100,000 numbers each written twice, the second time in reverse, give the text that names 1 to 100,000 in order; the short list of item 102's case 7 with a `10` keeps its text. Each judge must end within 5 s. Fails at RED: the first judge takes longer.

In `crates/shipmaster-core/tests/refusal_kinds.rs` (changed in place):

3. `every_kind_has_its_frozen_name`: the three new codes after `events_unreadable`, and 25 kinds. Fails at RED: 22 kinds.

In `crates/shipmaster-cli/tests/item_check.rs` (new). The project has the five files of "The fixtures" below.

4. `the_json_document_matches_its_golden_file`: item 902, byte for byte, after `<root>`. Fails at RED: exit 2.
5. `a_complete_card_has_no_gap_and_every_part_is_met`: item 901: every key, all 23 parts met and applying, the owners and two fields, the record with 54400, and a text view of the one last line. Fails at RED.
6. `a_mechanical_card_skips_the_parts_of_the_behavior_lane`: item 904: complete; the five parts do not apply and have `met: null`; `cases` null and `weighted_hundredths` 0. Fails at RED.
7. `a_part_that_was_not_judged_is_neither_met_nor_missing`: item 905: 12 gaps, owners `owner` and `prep`, the six parts of choice 3 with `met: null`, `lane` null, the title without its prefix. Fails at RED.
8. `an_unread_file_has_the_one_gap_unread_and_why`: item 903 (a bad `Lane:`) and a file that is not UTF-8: exit 0, `title`, `lane` and `source` null, one gap, `item_file_error`, 22 parts with `met: null`. Fails at RED.
9. `the_text_view_lists_each_gap_with_its_owner_then_one_line`: items 902 and 903, whole stdout. Fails at RED.
10. `a_project_that_is_not_a_folder_or_an_item_without_one_file_is_refused`: a missing folder, a file, a missing id (`90` beside `901`), the same through a relative path, a folder with no `docs/items`, two files; each in text and under `--json`; and an argument that is not UTF-8, in both. Fails at RED: exit 2.
11. `a_call_in_another_form_gets_the_usage_line`: ten forms (below), each in text and with `--json`; and `--json` before the folder. Fails at RED: the usage line of `run`.
12. `it_reads_inside_an_agent_session_and_writes_nothing`: four calls with each session variable give the same exit, stdout and stderr as outside, and no file under the root changes. Fails at RED: exit 2.
13. `the_project_is_a_path_and_needs_no_queue_file`: three relative forms, one through a link, give the canonical `project`, with no queue file list in `HOME`. Fails at RED.

In `crates/shipmaster-cli/tests/status_ready.rs` (new):

14. `every_status_item_carries_its_ready_card_and_source`: a gated and an ungated project: a complete card with a labeled source, a mechanical draft with a source and no label, a file that cannot be read and an id with no file; then each `ready` and `source` equals that of `item check`, and item 052's `card` stays. Fails at RED: no `ready` key.

In `crates/shipmaster-cli/tests/json_snapshots.rs` (its golden file changed in place):

15. `orq_status_v1_matches_its_golden_file`: each of the five items gains `ready` (fact 9) and `"source": null`. Fails at RED.

In `crates/shipmaster-cli/tests/json_names.rs` (changed in place):

16. `the_golden_files_are_the_shipmaster_documents_named_for_their_schema`: the list gains `shipmaster-item-check.json`, after `shipmaster-error.json`. Passes at RED (fact 1).

### The fixtures

Item 902, the golden file's input, as a fenced block (its markers count in the file, not here):

```text
# Item 902: A person sees every part of the card that is still missing today

Lane: behavior
Area: cli, json

## Discovery card

- Problem: a card can miss parts.
- Success signal: one command lists them.
- Source: https://example.invalid/b/2

## Frozen interface

<fill: the command>

## Acceptance criteria

1. It lists the gaps.
2. <fill: a criterion>
2. It exits 0.
```

- Item 901 has every part: `Lane: behavior`, `Area: cli`, the three bullets and `- Source: Board | https://example.invalid/b/1`, `## Choices` with `1. One reader.`, an interface line, two criteria, and a record with anchor `2dcf887`, `passed`, 12 cases, 400 lines and the check `a317792`.
- Item 903: `# Item 903: Bad lane`, `Lane: sideways`, `Area: cli`.
- Item 904: mechanical, `Area: docs`, the three bullets, one criterion, and a record with anchor, `passed` and `- Product lines: 0`.
- Item 905: `# A card with no prefix`, `Area: cli`, and one criterion. No `Lane:` line, no discovery card and no record.

The golden file `shipmaster-item-check.json` holds `"file": "docs/items/item-902-draft.md"`, `"item": "902"`, `"item_file_error": null`, `"lane": "behavior"`, `"project": "<root>/project with spaces"`, `"source": {"label": null, "url": "https://example.invalid/b/2"}`, the title of 64 characters, a `record` with every read value `null` and the three limits, and `"text": "shipmaster item check: item 902 is not ready: 11 gaps in docs/items/item-902-draft.md"`. Its `ready` has the 11 gaps below, the owners `owner`, `pm` and `prep`, and their texts joined with `, `. Its requirements, all with `applies: true`:

| Code | Owner | Field | Met | Gap |
|---|---|---|---|---|
| `unread` | prep | null | true | null |
| `title_missing` | owner | title | true | null |
| `title_too_long` | owner | title | false | `the title has 64 characters, over 60` |
| `title_is_id` | owner | title | true | null |
| `lane`, `area` | prep | null | true | null |
| `section`, `problem` | owner | problem | true | null |
| `signal` | owner | success_signal | true | null |
| `process` | prep | null | false | `no Process bullet with text under ## Discovery card` |
| `criteria` | pm | criteria | true | null |
| `criteria_numbering` | pm | criteria | false | `criterion numbers appear twice under ## Acceptance criteria: 2` |
| `choices` | prep | null | false | item 102's text |
| `frozen_interface` | prep | null | true | null |
| `placeholders` | prep | null | false | item 102's text for 2 markers: its count line, a line end and its marker line |
| `gate`, `gate_anchor`, `gate_result`, `gate_lines` | prep | null | false | item 102's texts |
| `lines_over` | prep | null | null | null |
| `gate_cases` | prep | null | false | item 102's text |
| `cases_over` | prep | null | null | null |
| `adversarial` | prep | null | false | item 102's text |

### The rows

- Case 10's texts are those of the frozen interface, with the path as typed: one row gives `../project with spaces` from `c.home`, and its text and `args.path` keep that form. `90` is refused as missing, though `item-901-full.md` exists.
- Case 11's forms: `item`; `item check`; `item check <p>`; `item check <p> 901 902`; ids `9-01`, `Item901` and `docs/items/item-901-full.md`; flags `--bogus` and `--json=1`; `item show <p> 901`. With `--json` added, each gives the usage document.
- Case 12's calls: items 902 and 903, in text and `--json`, and the missing id `90`.
- Case 13's forms, from the case's `home`: `../project with spaces`, `./../project with spaces/../project with spaces/` and `link`, a link to the project.

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 1 and 2). Only cases 3, 15 and 16 of the older files changed, each in place. Near this item, and as they are: `ready_card.rs` and `card_types.rs` of the core, `item_ready.rs`, `item_card.rs` and `item_files.rs` of the item-files adapter, and in the CLI `status.rs`, `status_title_step.rs`, `json_errors.rs`, `argv_utf8.rs` and `session_guard_names.rs`, and the arch tests (`app_surface.rs`).

| Boundary | Cases |
|---|---|
| Each owner and field, each code | 1, 3 |
| Linear time, and the text and order of item 102 | 2 |
| Met, missing, not judged, not applying | 5, 6, 7, 8 |
| The text view | 5, 9 |
| A refusal of each kind, text and JSON | 10 |
| Usage, text and JSON | 11 |
| Inside a session, nothing written | 12 |
| A path, relative or through a link, and no queue file | 13 |
| The status keys, gated or not, with the same objects | 14, 15 |
| The golden files | 4, 15, 16 |

## Limits and open points for later items (not tested here)

- L1: the check reads the checkout only. A card can show no gap here and still not be on `main`, or differ from it. Item 104 adds that.
- L2: a `docs/items` that cannot be listed gives `unread`, with `file` `docs/items` (fact 3). A kind of `ItemError` added later gives `unread` with an empty `file`.
- L3: the text view prints the text of `placeholders` on two lines (choice 7, fact 11). A reader that splits the view at line ends sees a line with no code. The JSON is the contract.
- L4: the paths in the refusals are printed as typed, with no quoting. A line end in the path becomes a space, in the text and in `args.path`, as item 082's `Refusal::new` and `with_arg` fold every part and value. So the three lines stay three, and `args.path` is then not the path that was typed.
- L5: `status` judges every item it shows, also items that are done. The judge is linear now, and each file is read once, as before.
- L6: `owners` and `field` are named for the app and for item 112. No command writes a field yet.
- L7: the name of a project in a queue file is not taken (choice 1).
- L8: for a project that `status` cannot read, such as a folder with no git, `status` shows `unread` for each item, while `item check` reads the file (fact 13). Item 052's `card` says `unread` there on main too. The app reads the project's `problem` first.
- L9: an item file that is a link is judged at its target, and `file` names the target: relative when it is inside the project, absolute when it is outside. The item-files reader does this today (`item_outside.rs` of the adapter); the check keeps it. The title rules still use the id that was asked, so a link to another item's file gives `title_missing`.

## Pre-RED gate

- Anchor: 4ae0f2c
- Result: passed
- Cases: 16
- Product lines: 392

## Expected size

16 cases: 13 new and 3 changed in place, of which case 16 is a control. The cap is 24. At RED, 15 fail.

Product lines, measured against main at 4ae0f2c, without tests and docs: 392 added and 12 removed. The app has 271 (`item.rs` 191, `json.rs` 79, `lib.rs` 1), the CLI 52 (`item.rs` 40, `argv.rs` 8, `main.rs` 4), and the core 69 (`lib.rs` 20, `ready.rs` 32, `status.rs` 17). The RED's stubs are 16 of them. At the factor 1.36 that is 533 expected lines. Tests: 957 lines in three new files, 5 added and 1 removed in two older ones, 329 lines of golden files, and one changed line of their README. Docs: 9 added lines in four files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the command stays here (cases 1, 3 to 13 and 16, since its views use `GapOwner::code` and `ReadyGap::field`), and the status keys with the linear judge become an item of their own (cases 2, 14 and 15).

## For the desktop app

> New: `shipmaster item check <project> <id> --json` prints `shipmaster-item-check` v1. Pass the project's `path` from `shipmaster status`. Show each requirement by `code`, with its `gap` as the text; a code you do not know is shown by its `gap`. `met: null` means "not judged" or "does not apply" (see `applies`), never "met". `shipmaster-status` items gain `ready` and `source`, the same objects, for every project. The refusals are `shipmaster-error` with the codes `project_not_found`, `item_file_missing` and `item_file_ambiguous`, whose `args` name the folder under `path`. `file` is relative to the project, but for a link that leads outside it. These differ from the draft of 2026-12-12: no `branch`, `areas` or `card` in the check, no `text` or `args` in a requirement, `ok` is now `met` and can be `null`, `field` is new, `item_file_error` is new, the factor is 136, the summary text is `shipmaster item check: item <id> is not ready: <n> gaps in <file>`, and the refusal args use `path`, not `project`.
