# Item 155: A non-UTF-8 word that item does not take is usage

Lane: behavior
Area: cli
Branch: item/155-item-argv-usage
Escape: E43 (POC-058)

Status: draft by Claude, 2026-12-22, for the RED. The pre-RED gate ran the same day in a scratch clone of main at 261abbf, as two commits on a branch: the RED, then the GREEN (facts below). It replaces a first gate on e1f4789, which came before item 106 added `item ready` and so gave `ready` no slots.

This fixes behavior of item 103 (the `item` arm of the argument decoder), item 105 (its `new` label) and item 106 (its `ready` label), which no release holds yet: the last tag, `shipmaster-v0.51.0`, is from before item 103 (`git tag --contains 7d98561`, `git tag --contains ae76b50` and `git tag --contains f210f4f` print nothing). So the RED runs `shipcraft red` without `--fix`. If a release with item 103 is out when the RED starts, it runs `shipcraft red --fix --fixes-release <that tag>`, the first tag that `git tag --contains 7d98561 --sort=v:refname` prints. No `--reported-at` either way: the repro gives the day the defect was found (2026-12-21), not a time. The item has no `Fixes release:` line, so Shipmaster runs a plain `shipcraft red` (item 040 choice 1); `Fixes release: unknown` would give a bare `--fix`, if the owner wants this counted as a fix of item 057's shipped rule (the escape record names item 057 as where it escaped from).

What changes:
- After `shipmaster item`, the first argument that is not UTF-8 and does not start with `-` is refused in three lines (exit 1) only when it stands in a slot its subcommand takes: `<project>` or `<id>` after `check` or `ready`, `<project>`, `<id>` or `<slug>` after `new`.
- Everywhere else it is usage (exit 2): the subcommand word itself (`item <FF>`, `item ch<FF>eck p 001`), a word after a subcommand that does not exist (`item bogus x<FF>`), and a word past the last slot (`item check 001 extra x<FF>`, `item new p 001 slug x<FF>`, `item ready p 901 x<FF>`). The usage line is that of `item new` or `item ready` when the first word after `item` that does not start with `-` is `new` or `ready`, else that of `item check` (item 105 choice 12, item 106 choice 17). Under `--json` it is the `shipmaster-error` document with `code` `usage` and that `command`.
- Today all of them get the refusal `argument x� is not UTF-8` under the label `item check` (or `item new`, or `item ready`), exit 1, while the same words in UTF-8 get the usage line, exit 2.
- Nothing else changes: a non-UTF-8 value in a slot is refused as today, also when a later word is missing or extra (item 057 choice 2); a non-UTF-8 flag is usage as today; no other command changes.

Choices:
- choice 1: the position decides, not the arity check. The decoder counts the words before the bad one that do not start with `-` (so `--json` anywhere is skipped) and compares that count with the slots of the subcommand the first word names. This keeps item 057 choice 2 for a value in a slot (`item check p<FF>`, with no id, stays refused), and treats `item`'s subcommand word as spec-06 treats a command word.
- choice 2: a word after a subcommand that does not exist is usage, as any word after an unknown command is (item 057 choice 5): such a subcommand takes no values. Its label is `item check`, as item 105 choice 12 and item 106 choice 17 say for any first word but `new` and `ready`.
- choice 3: a word past the last slot is usage, as the repro asks. This differs from `shipmaster status a b<FF>`, which item 057 choice 2 refuses, and whose locked row in `argv_utf8.rs` stays. See L1.
- choice 4: one private function in `argv.rs` holds the rule; `item::sub` (through `argv.rs`'s `item_sub`) and `item::usage_of` are reused. No new refusal code, text, usage line or JSON key.
- choice 5: this item narrows one sentence each of items 103, 105 and 106, which said that a non-UTF-8 argument after `item` gets the refusal unless it starts with `-` (item 103's Frozen interface; item 105's, with `item new`; item 106 choice 17, with `item ready`). Now only a word in a slot does. No locked test holds a row this changes: the refusal of `item ready p<FF> 901` in `item_ready.rs` is a value in a slot and stays.
- choice 6: spec-06 point 1 gains one bullet for `item`'s subcommand word and slots. Spec-04 says nothing about non-UTF-8 arguments of `item` and does not change.

Sources: `docs/escapes/repro/poc058-E43.md`; `.shipcraft/escapes/43.toml`; spec-06 point 1; items 057 (choices 2 and 5), 073 (choice 7), 103 (the `item` arm, its Frozen interface line on non-UTF-8 arguments), 105 (choice 12) and 106 (choice 17); `crates/shipmaster-cli/src/argv.rs` and `item.rs`; the tests `argv_utf8.rs`, `item_check.rs` (`a_call_in_another_form_gets_the_usage_line` and the refusal of `item check proj<FF> 901`), `item_new.rs` (`a_call_in_another_form_gets_the_usage_line`), `item_ready.rs` (`a_call_in_another_form_gets_the_usage_line`, with the refusal of `item ready p<FF> 901`) and `json_errors.rs`.

## Discovery card

- Problem:
  - `shipmaster item bogus x<FF>` and `shipmaster item check 001 extra x<FF>` print the three-line refusal `argument x� is not UTF-8` under `item check`, exit 1. The same arguments in UTF-8 print the `item check` usage line, exit 2. The person is told to rename a file for a word that names no file, and a script reads a refusal where it should read usage.
  - The `item` arm came with item 103, which had one subcommand; it sends every non-flag argument to the refusal. Item 105 added `new` and item 106 added `ready` with the same rule.
- Success signal:
  - The two repro commands print the `item check` usage line and exit 2, in text and under `--json`.
  - Every value in a slot that is not UTF-8 is still refused with today's three lines and label; every non-UTF-8 flag is still usage.
- Out of this item:
  - the same pattern for `status`, `pending`, `report`, `run`, `queue`, `answer`, `close`, `start` and `wait` (L1);
  - an id slot that holds a word that could never be an id (L2).
- Process:
  - RED stubs: none. The interface is the command line, which exists; the RED commits one test file.
  - The GREEN makes one commit and stops above 60 measured product lines.

## Measured for this item

"Run" means run in a scratch clone of main at 261abbf on macOS, with the built program; "read" means read in the code.

1. Run on main: both repro commands print the refusal under `item check` (in the JSON document's `command`), exit 1. So do `item <FF>`, `item ch<FF>eck p 001`, `item show p<FF> 001`, `item check p 001 x<FF>`, `item new p 001 slug x<FF>` (under `item new`) and `item ready p 901 x<FF>` (under `item ready`).
2. Run (the UTF-8 path, which this item does not touch): `item bogus x` and `item check 001 extra x` print `shipmaster: usage: shipmaster item check <project> <id> [--json]`, exit 2; `item ready p1 901 x` prints the `item ready` line, exit 2.
3. Read: `argv::decode` (`crates/shipmaster-cli/src/argv.rs`) has one arm for a non-flag argument of `item`: `refuse(&format!("item {}", item_sub(...)), ...)`, where `item_sub` calls `item::sub` and gives `new`, `ready` or `check`. It does not look at the argument's position. `git log -S'refuse("item check"'` gives 7d98561 (item 103); the `item new` label is ae76b50 (item 105) and the `item ready` label f210f4f (item 106).
4. Read: no release holds any of these commits; the last tag is `shipmaster-v0.51.0`.
5. Run on the first gate (e1f4789): the first case fails on main 5 runs out of 5, each row with exit 1 and the refusal. The defect is deterministic.
6. Run, the gate: RED c528ae5 (the test file only): 4 of 6 cases fail, the 2 controls pass; the `ready` rows of case 4 fail with the refusal under `item ready`, exit 1. GREEN 6397f7a: 6 of 6 pass; `argv_utf8` 11, `item_check` 10, `item_check_main` 10, `item_new` 10, `item_ready` 14 and `json_errors` 5 pass, unchanged. The whole workspace at the GREEN: 1,910 tests in 434 test binaries, 1,904 passed and 6 failed on a run deadline under a load average of about 13, unrelated to `argv.rs` (`judge_regressions` 3, `run_fix`, `run_caps` and `run_merge_wait_worktree` 1 each); rerun alone, all 6 pass. `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean.
7. Read: `crates/shipmaster-arch/tests/home_variables.rs` asks every test file that runs the binary to name `"SHIPMASTER_HOME"`; the new file sets it and goes through `run_support.rs`'s `clean_command`.
8. Run, wrong GREENs. On the first gate (e1f4789): one slot too many after `check` fails cases 1 and 4; usage only for the subcommand word (every later word refused) fails cases 1, 3 and 4. On this gate (261abbf): the GREEN without the `ready` slots (the rule for `check` and `new` only) fails case 5 (`item ready p<FF> 901`, `item ready p 9<FF>01` and `item ready p<FF>` get the `item ready` usage line, exit 2, instead of the refusal) and the locked `item_ready.rs` case `a_call_in_another_form_gets_the_usage_line`. So the cases tell the slots apart, not just the first word, and they hold `ready`'s slots.

## Behavior

For `shipmaster item ...` whose first non-UTF-8 argument `A` is at position `k` among the arguments after `item`:

- `A` starts with `-`: usage, as today (the `item new` or `item ready` line when the first word that does not start with `-` is `new` or `ready`, else `item check`'s).
- Else let `W` be the arguments before `A` that do not start with `-`:
  - `W` starts with `check` and has 1 or 2 words: refused, `command` `item check`, as today.
  - `W` starts with `new` and has 1 to 3 words: refused, `command` `item new`, as today.
  - `W` starts with `ready` and has 1 or 2 words: refused, `command` `item ready`, as today.
  - Else (`W` is empty, starts with another word, or is longer): usage, the `item new` line when the first word after `item` that does not start with `-` is `new`, the `item ready` line when it is `ready`, else `item check`'s.

The first non-UTF-8 argument still decides, before any other usage check, as item 057 choice 2 says; only which of the two answers it gets changes.

### Docs (the GREEN's edit)

- `docs/specs/spec-06-environment-contract.md`, point 1's Rule: one bullet before the one on `OsString`, saying that after `shipmaster item` the subcommand word is a command word, that a value is a word in a slot its subcommand takes (`check` and `ready` take `<project>` and `<id>`, `new` also `<slug>`), and that a non-UTF-8 subcommand word, a word after a subcommand that does not exist and a word past the last slot are usage (item 155).

## Frozen interface

The command line, unchanged in form:

```text
shipmaster item check <project> <id> [--json]
shipmaster item new <project> <id> <slug> [--json]
shipmaster item ready <project> <id> [--json]
```

Usage, exit 2, on stderr (stdout empty), or under `--json` the `shipmaster-error` document, version 1, on stdout (stderr empty) with `command` `item check`, `item new` or `item ready`, `code` `usage` and `text` the line:

```text
shipmaster: usage: shipmaster item check <project> <id> [--json]
shipmaster: usage: shipmaster item new <project> <id> <slug> [--json]
shipmaster: usage: shipmaster item ready <project> <id> [--json]
```

The refusal, exit 1, unchanged (item 057), `<shown>` the argument through `to_string_lossy`; under `--json` the document with `code` `argument_not_utf8`, `command` `item check`, `item new` or `item ready`, and `args` `{"argument": "<shown>"}`:

```text
shipmaster refused: argument <shown> is not UTF-8
Why: shipmaster reads paths and item ids as UTF-8 text, and its journal, queue and slot files hold them as UTF-8
Next: give that argument in UTF-8 (rename the file or folder if its name is not), then run shipmaster again
```

No Rust name is frozen: the rule lives in a private function of `crates/shipmaster-cli/src/argv.rs`, and `decode` keeps its signature.

## Acceptance criteria (countable)

In `crates/shipmaster-cli/tests/item_argv_utf8.rs` (new). `<FF>` is the byte 0xFF. Each row runs in text and with `--json` appended (a row that names `--json` itself is a JSON row both times), and each case runs all its rows before it fails. No row writes the data folder.

1. `the_repro_of_e43_gets_the_item_usage_line`: `item bogus x<FF>` and `item check 001 extra x<FF>`: the `item check` usage line, exit 2. Fails at RED: the refusal, exit 1 (the repro).
2. `a_subcommand_word_that_is_not_utf8_is_usage`: `item <FF>`, `item ch<FF>eck p 001`, `item n<FF>ew p 001 slug`, `item --json p<FF> 001` and `item <FF> p<FF> 0<FF>1`: the `item check` usage line. Fails at RED.
3. `a_word_after_a_subcommand_that_does_not_exist_is_usage`: `item show p<FF> 001`, `item show p 0<FF>1`, `item Check p<FF> 001`, `item news p 001 s<FF>` and `item show --json p<FF>`: the `item check` usage line. Fails at RED.
4. `a_word_past_the_last_slot_is_usage`: `item check p 001 x<FF>`, `item check p 001 a x<FF>` and `item check --json p 001 x<FF>`: the `item check` line; `item new p 001 slug x<FF>`, `item --json new p 001 slug x<FF>` and `item new p 001 slug a x<FF>`: the `item new` line; `item ready p 901 x<FF>` and `item ready --json p 901 x<FF>`: the `item ready` line. Fails at RED.
5. `a_value_the_subcommand_takes_is_still_refused` (control): the refusal, whole, with its label and `args`, for `item check p<FF> 001`, `item check p 0<FF>1`, `item check p<FF>` (no id), `item check p<FF> 001 x`, `item --json check p<FF> 001`, `item check p<FF> 0<FF>1` (names `p�`), `item new p<FF> 001 s`, `item new p 0<FF>1 s`, `item new p 001 s<FF>`, `item new p<FF>`, `item new --json p 001 s<FF> x`, `item ready p<FF> 901`, `item ready p 9<FF>01` and `item ready p<FF>`. Passes at RED.
6. `a_flag_that_is_not_utf8_is_still_usage` (control): `item -<FF>`, `item check p 001 -<FF>`, `item check --js<FF>on p 001` and `item show -<FF>`: the `item check` line; `item new p 001 -<FF>` and `item --x<FF> new p 001 s`: the `item new` line; `item ready p 901 -<FF>`: the `item ready` line. Passes at RED.

Locked tests of main that this item touches: none changes. `argv_utf8.rs` (`first_non_utf8_argument_decides_before_other_usage_errors`, with `status a b<FF>` refused), `item_check.rs`, `item_new.rs` and `item_ready.rs` pass unchanged at the GREEN.

Once merged, the escape is closed with `shipcraft escape close 43 --suite crates/shipmaster-cli/tests/item_argv_utf8.rs --test the_repro_of_e43_gets_the_item_usage_line`.

## Limits and open points for later items (not tested here)

- L1: the repro says `status x y <FF>` "shows the same pattern". It does, and on purpose: item 057 choice 2 refuses `status a b<FF>`, and a locked row of `argv_utf8.rs` holds it. So after this item `item check p 001 x<FF>` is usage while `status a b<FF>`, `run p 002 x<FF>` and `report p 001 x<FF>` stay refused. Making every command treat a word past its last slot as usage changes that locked row and item 057's choice; it is a decision for the owner and an item of its own.
- L2: a word in the `<id>` slot that could never be an id (`item check p x<FF>`) is refused, not usage, as `run`'s `<item>` is (spec-06 point 1, item 057 choice 3).
- L3: `item check p<FF>` with no id is refused, not usage (item 057 choice 2), and so are `item ready p<FF>` with no id and `item new p<FF>` with no id or slug.
- L4: on Linux the gate did not run; the rule reads bytes only and has no platform branch.

## Pre-RED gate

- Anchor: 261abbf
- Result: passed
- Cases: 6
- Product lines: 19
- Adversarial check: 261abbf

The adversarial check: a session other than the author's, on the finished gate. At the RED, all 40 rows of cases 1 to 4 fail with the refusal, exit 1, and the two controls pass; the RED's source is main's, so case 1 is the escape on main. At the GREEN, the new file and `argv_utf8`, `item_check`, `item_check_main`, `item_new`, `item_ready` and `json_errors` pass 5 runs out of 5 (66 cases each run), and the whole workspace passes, 1,910 of 1,910; `cargo fmt --check` and clippy are clean. Five wrong GREENs each fail a locked case: `new` one slot short fails case 5 and the locked `item_new.rs` case `a_call_in_another_form_gets_the_usage_line`; `check` one slot too many fails cases 1 and 4; counting `--json` as a word fails case 5; reading the subcommand from `item_sub` (which also looks past the bad word) instead of the words before it fails cases 1 and 3; a case-insensitive `Check` fails case 3. No test asserts more than the contract says, none waits on time, and no locked test or item contract on main says otherwise: items 103, 105 and 106 lock only non-UTF-8 values in a slot, and `status a b<FF>` stays refused (L1). The 6 cases and 19 added lines are as stated. One gate hazard, not a contract bug: a test binary built into a target folder that another build shares can run the other build's `shipmaster`, so a run in a shared target folder must hold it alone.

## Expected size

6 cases, all new, in one new test file; 2 are controls. The cap for a fix item is 24. At RED, 4 fail.

Product lines, measured against main at 261abbf, without tests and docs: 19 added and 1 removed in `crates/shipmaster-cli/src/argv.rs`, 26 at the factor 1.36. The cap for a fix item is 600. Tests: one new file of 293 lines. Docs: 1 added line in spec-06.

## For the desktop app

> Nothing changes for the app: it calls `shipmaster item check`, `item new` and `item ready` with UTF-8 arguments, and every document, code and text stays as it is. A script that passes a non-UTF-8 word outside `<project>`, `<id>` or `<slug>` now gets `code` `usage` (exit 2) instead of `argument_not_utf8` (exit 1).
