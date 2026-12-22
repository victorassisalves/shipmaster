# Item 158: A removed worktree does not end an item whose PR is open

Lane: behavior
Area: queue, status, pending
Branch: item/158-worktree-removed-is-not-done
Fixes release: shipcraft-orchestrator-v0.3.0

This is a fix of shipped behavior: item 022 (PR 28, 55119ab) gave the planner's step 5 its `Done` for a branch with no checkout whose last journal row is an `ok` end of `green` or `fix`. The RED runs `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.3.0`, without `--reported-at`: the record gives only the date of the first report (2026-12-17, the review of item 151), and no commit pins its time. The release comes from git, not from the record: `git blame` of step 5 in `crates/shipmaster-core/src/queue.rs` names 55119ab, and `git tag --contains 55119ab` gives `shipcraft-orchestrator-v0.3.0` first. The record names item 147 (PR 216), whose change round is the path the reproduction takes; the rule that gives `done` is item 022's.

Escape: E40 (POC-058), recorded as Shipcraft escape 40 (`.shipcraft/escapes/40.toml`), with its reproduction in `docs/escapes/repro/poc058-E40.md`.

What changes: an item whose branch exists, which has no worktree and is not in the old layout, whose last row is an `ok` end of `green` or `fix`, and which has no counting `merged` or `closed` row, waits for a person as `ok_end`; it is no longer `done`. So `shipmaster status` shows `waits for a person: <phase> ended ok`, and `shipmaster pending` lists it as a `pr_stage` entry with its PR, its next text and the command that resumes it (the repro's rule, spec-05: an item is done when its PR merged, or a person closed it, not when its checkout is gone).

What does not change: an item with a counting `merged` or `closed` row is done as today (items 065 and 133); a branch with no checkout whose last row is anything else still waits as `branch_exists`; the queue still never starts an item whose branch exists with no worktree, a `retry` answer or not (spec-05); every text, key, action and command of `status` and `pending` for `ok_end` is today's; exit codes and streams.

Order and release: any time. It needs no other item and no mechanical pre-item.

Status: draft by Claude, 2026-12-22, for the RED. The pre-RED gate ran the same day in a scratch clone of main at fe04cfe, as two commits on a branch: the RED, then the GREEN (facts below). "Run" means that gate, on macOS, with real git and fakes of `gh`, `shipcraft` and the agent, as the CLI tests use them; "read" means read in the code, not run. A second session rechecked it on main at 261abbf (after items 154 and 106): the RED and GREEN commits applied on top, the first case still fails on main as the escape says, and the whole workspace passes at GREEN (1,907 of 1,907).

- choice 1: one rule changes, step 5 of `decide` (`crates/shipmaster-core/src/queue.rs`): its `ok` end after red gives `WaitsForPerson(PersonReason::OkEnd(phase))` in place of `Done`. Step 5 keeps its place before step 7, so a `retry` answer does not pass it and the queue never starts the item (spec-05's rule on a branch with no worktree). The `merged` and `closed` step before it is untouched.
- choice 2: the reason is `ok_end`, not `branch_exists`. `branch_exists`'s action is `clean_branch`, which tells the person to delete a branch whose PR may hold unpushed work and gives no command; `ok_end`'s action `pr_stage` names the PR from the queue log, says not to merge before a change is pushed (item 151), and gives the command that resumes the item, which adds the worktree back from the branch (case 1 runs it). Item 138's `close` with `--from-report` applies to it when `shipcraft report` shows the work merged.
- choice 3: the entry's `accepts` is `[]`, as item 151 already gives an item with a branch and no worktree (`NoteBar::NoWorktree`); nothing in `pending.rs` changes.
- choice 4: item 138 choice 7 noted that such an item "is in no list"; after this item it is listed, so the two cases of item 138 that relied on it being done now see its entry turn into `close` once merged.
- choice 5: the locked cases that used an `ok` end with a kept branch as their way to make an item done are changed in place in one of two ways. Where the case tests step 5 itself, its expectation becomes the new state. Where the case only needs some done item, it gains a `merged` row, or drops the row that used the old rule when a `merged` and a `closed` row are already there; its expectation does not change.

Sources: `docs/escapes/repro/poc058-E40.md`; items 022 (step 5), 065 (the `merged` row and its case 12), 133 (`closed`), 138 (choice 7), 147 and 151 (the change round and its `pending` text); `docs/specs/spec-05-queue-and-limits.md` ("In progress, done, and waiting for a person"), `docs/specs/spec-04-cli.md` (`shipmaster pending`).

## Discovery card

- Problem:
  - A `--worktree --queue` run reaches the PR stage and stops before the merge, for example after a `change` round committed and before it pushed. A person removes the item's worktree with `git worktree remove`, which drops its record. `shipmaster status` then says `done` and `shipmaster pending` is empty, though the PR is open and lacks the change.
- Success signal:
  - That item shows `waits for a person: fix ended ok` (or `green`), and `pending` lists it with PR #13, the text of item 151 and the command that resumes it; the command pushes the change and ends the item once the PR merges.
  - An item with a `merged` or `closed` row is still done.
- Out of this item:
  - what `shipmaster answer` prints for a `retry` on an entry whose branch has no worktree (L2);
  - a worktree whose folder is gone while git still lists it (PR 219's regression cases, as they are).
- Process:
  - RED: three new cases in one new test file, and eleven locked cases changed in place (below); no stub, no product file. It runs `cargo fmt` and clippy first, then the `--fix` command above.
  - GREEN: one commit, `queue.rs` and the spec-05 bullet. It stops above 600 measured product lines.
  - Once merged, the escape is closed with `shipcraft escape close 40 --suite crates/shipmaster-cli/tests/worktree_removed_open_pr.rs --test a_stopped_change_whose_worktree_was_removed_is_not_done_and_is_pending`.

## Measured for this item

Read and run at fe04cfe.

1. The cause, read: `decide` (`crates/shipmaster-core/src/queue.rs`) step 5, `if item.branch && !item.worktree && !item.old_layout`, returns `Done` when the last row is an `ok` end of `green` or `fix` (`is_ok_end_after_red`). After a stop at the PR stage the last row is that end: the GREEN's, or the change round's `ok` row (item 147 choice 5 writes it before the push). The PR stage and the merge wait write no attempt row, so nothing tells a stop from a merge made before item 065.
2. Which states reach it, read: rule 4 comes first, so a `refused`, `failed` or `wrong test` end is not affected. With the branch deleted too, step 7 already gives `ok_end` today. Only the kept branch with no worktree gives `done`.
3. The defect, run (RED 3169d86 on fe04cfe): case 1 fails 5 runs out of 5 at its first state check, with `"state":"done","text":"done"` for item 901 after the change round's interrupt and `git worktree remove`; the PR fake still holds the old head. At the same point `shipmaster pending --json` gives no entry (run once, on that first RED commit, with a print of `pending` and `status` added before case 1's first assert: `PENDING [] STATUS "done"`). Cases 2 and 3 fail on the same `done`.
4. Eleven locked cases depend on the old rule (below, "Locked cases changed in place"); with only the product line changed they fail, and nothing else in the workspace does.
5. Two wrong fixes, run against the RED's tests in a first RED commit that differed only by two unused helpers of the new file and `--force` on `git worktree remove`. (a) `BranchExists` in place of `Done` fails cases 1, 2 and 3 and changed cases 4, 5, 6 and 7. (b) Step 5 dropped, so the item falls to step 7 and a `retry` passes it, fails case 3 (the queue starts the item) and changed case 4.
6. Run, the RED commit (3169d86, checked out alone): `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` pass; the ten affected test binaries give 115 passes and 7 failures (cases 1, 2, 3 and changed cases 4, 5, 6 and 7).
7. Run, the GREEN commit (546b221): the same checks pass; the ten binaries give 122 passes. The whole workspace (`cargo nextest run --workspace`) gives 1,893 passes and no failure, the 3 new cases among them. The test files at the GREEN are those of the RED, byte for byte.
8. Product lines, run: the GREEN adds 5 lines and removes 5 under `crates/*/src` (`git diff --numstat fe04cfe`), all in `queue.rs`. At the factor 1.36 that is 7.
9. The hand rerun, run: after the worktree is removed, the command `pending` gives, `shipmaster run <project> 901 --worktree --queue=<file>`, adds the worktree for the kept branch, pushes the change to PR #13, waits for the merge and ends the item; `status` then says `done` and `pending` is empty (the tail of case 1, at GREEN).

## Behavior

### `shipmaster-core`

Step 5 of `decide`:

| Facts (branch kept, no worktree, not the old layout, no counting `merged` or `closed` row) | Today | After |
|---|---|---|
| last row an `ok` end of `green` or `fix` | `Done` | `WaitsForPerson(OkEnd(<phase>))` |
| any other last row, or no row | `WaitsForPerson(BranchExists)` | the same |

A `retry` answer changes neither row.

### Docs

`docs/specs/spec-05-queue-and-limits.md`, after the bullet on `merged` and `closed` rows: an item that is not done by that rule, whose branch exists, which has no worktree and is not in the old layout, and whose last row is an `ok` end of `green` or `fix`, waits for a person as `ok_end`, not done: its PR may still be open, and the PR stage may have stopped before it pushed a change (item 158, escape E40). Only a `merged` or `closed` row, or a run that reads the merge, makes it done. Its `shipmaster pending` entry is a `pr_stage` entry whose `accepts` is `[]`.

## Frozen interface

Nothing public changes. The new cases run the built binary as `change_not_pushed.rs` (item 151) does, with its fixture copied: a project with item 901 (`Lane: mechanical`, `Area: a`), branch `item/901-w`, worktree `<project>.orq/item-901`, queue file `queues/q.toml` with `now = ["p1 901"]`, fakes of `shipcraft`, `gh` (PR 13 at `https://example.invalid/pull/13`) and `codex` in `bin/`. They read:

- `shipmaster status <file> --json`: the entry of item 901, its `state` (`waits_for_person`, or `done`), `reason` (`ok_end`) and `text` (`waits for a person: green ended ok`);
- `shipmaster pending <file> --json`: `entries`, each with `id` (`p1/901/ok_end/fix-1` or `p1/901/ok_end/green-1`), `action` (`pr_stage`), `pr.number` (13), `next`, `command.argv` (`[<bin>, "run", <project>, "901", "--worktree", "--queue=<file>"]`) and `accepts` (`[]`);
- `shipmaster answer <file> p1/901/ok_end/green-1 retry`, whose output no case checks, and `shipmaster queue <file> --once`.

The `next` texts are today's: item 151's for a change not read on the PR (`the PR stage stopped after the change <c>, and no queue log shows that change on PR #13; ...`), and the `ok_end` text with a PR (`the PR stage stopped; merge PR #13 yourself once its checks pass (shipcraft merge 13; shipmaster never merges), then run the command, which sees the merge, ends the item and removes its worktree; run it before the merge and it waits for the merge again, starts a paid fix or review, or refuses again`).

The core's cases call `plan_queue`, `status_view`, `pending_view` and the wait's entry with their port fakes, as today.

## Acceptance criteria (countable)

New cases, in a new file `crates/shipmaster-cli/tests/worktree_removed_open_pr.rs`.

1. `a_stopped_change_whose_worktree_was_removed_is_not_done_and_is_pending`: item 901 with a green `ok` end and PR 13 open at HEAD `<h>`; a `retry` with a note starts a change round through `shipmaster queue --once`, which commits `<c>`; the gh fake holds the read of the PR, and SIGINT stops the run before the push (the refusal `shipmaster run was interrupted`). Then `git worktree remove` (without `--force`, as in the repro) drops the worktree and its record; the branch stays, and the PR fake still holds `<h>`. `status` gives `waits_for_person`, reason `ok_end`; `pending` lists exactly one entry, `p1/901/ok_end/fix-1`, action `pr_stage`, PR 13, item 151's `next` with `<c>`, the rerun command and `accepts` `[]`. Then the command run by hand ends 0, the PR fake holds `<c>`, `status` gives `done` and `pending` is empty. Reproduces E40: fails at RED, 5 runs out of 5, on `"state":"done"`.
2. `a_green_item_whose_worktree_was_removed_before_the_merge_is_not_done`: item 901 with a green `ok` end, the queue log's `pr #13` and waiting lines, no item lock; the worktree removed. `status` gives `waits_for_person`, `ok_end`, `waits for a person: green ended ok`; `pending` lists `p1/901/ok_end/green-1`, `pr_stage`, PR 13, the `ok_end` text with PR 13, the rerun command and `accepts` `[]`. Fails at RED.
3. `a_retry_never_starts_an_item_whose_worktree_was_removed`: the state of case 2, then `shipmaster answer ... retry` and `shipmaster queue <file> --once`: exit 0, no `queue: starting` line in the item's log, no worktree, no agent session; `status` gives `waits_for_person`, `ok_end`. Fails at RED (on `done`); it is the case that wrong fix (b) fails.

| Boundary | Cases |
|---|---|
| The repro: a change round stopped before the push, then the worktree removed | 1 |
| A green PR stage stopped before the merge, then the worktree removed | 2 |
| A `retry` on that state | 3 |
| Step 5 itself, in the planner and in the views | 4 to 7 |
| A done item, by a `merged` or `closed` row | 8 to 14 |

### Locked cases changed in place

Each change carries the comment ``// Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.`` Nothing else in a case changes, but the one import named below.

The expectation becomes the new state (fail at RED, pass at GREEN):

4. `branch_without_checkout_is_done_only_after_ok_green_or_fix` (`crates/shipmaster-core/tests/queue_plan.rs`, item 022): 004 (green `ok`, kept branch) in Now and Later gives `WaitsForPerson(OkEnd(Green))`, and 008 (fix `ok`) `WaitsForPerson(OkEnd(Fix))`, in place of `Done`; the file's `use EntryState::{...}` drops `Done`, which no case uses any more.
5. `a_merged_item_still_checked_out_is_closed_after_its_checkout` (`crates/shipmaster-core/tests/pending_merged.rs`, item 138): the `elsewhere` layout with a green `ok` end loses its special branch (no entry, merges change nothing); it now has its `ok_end` entry, which the merge read turns into `close`, as the other layouts.
6. `with_no_checkout_the_command_closes_the_item` (same file, item 138): the green `ok` end with a kept branch has one entry, and the merge read turns it into `close`, as the `refused` and `failed` rows.
7. `ok_end_without_merge_row_keeps_todays_state` (`crates/shipmaster-cli/tests/status_merged.rs`, item 065 case 12): 906 gives `now p1 906: waits for a person: green ended ok; areas a906; last green 1 ok`.

The case keeps a done item by a `merged` or `closed` row (pass at RED and at GREEN):

8. `only_fresh_now_is_gated_and_unrecorded_card_is_unread` (`crates/shipmaster-core/tests/plan_card.rs`, item 052): 904 gains `.with_merged()`; still `Done`.
9. `a_done_item_ends_at_once` (`crates/shipmaster-core/tests/wait.rs`, item 144): the source `green` is dropped; `merge` and `closed` stay.
10. `a_finished_item_never_shows_queued` (`crates/shipmaster-core/tests/pending_message.rs`, item 149): the kind `ok-branch` is dropped; `merged`, `merged-worktree` and `closed` stay.
11. `view_explains_all_person_reasons_and_done` (`crates/shipmaster-core/tests/status_view.rs`, item 028): `setup7` gives 902 a `merged` row after its two rows; `TEXT7` does not change.
12. `getters_slot_templates_and_repeat_reads_are_stable` (same file): it reads `setup7`, changed as in case 11; its values do not change.
13. `fresh_and_done_items_are_absent` (`crates/shipmaster-cli/tests/pending.rs`, item 053): 902's journal gains a `merged` row; still absent.
14. `a_left_branch_needs_a_person_unless_the_journal_says_done` (`crates/shipmaster-cli/tests/status.rs`, item 028): 902's journal gains a `merged` row; still `done`.

### Locked cases the change could affect

None other changes: the whole workspace passes at the GREEN (fact 7). The closest, as they are: `status_merged.rs`'s other cases (a merged item with or without a branch or worktree), `change_not_pushed.rs` (item 151, the worktree kept), `worktree_gone_regressions.rs` (PR 219, a worktree git still lists), and `queue_plan.rs`'s `last_failed_refused_or_wrong_test_end_requires_person_before_other_gates` (rule 4 before step 5).

## Limits and open points for later items (not tested here)

- L1: every item whose PR was merged while no `shipmaster run` waited for it (by hand after a stop, with GitHub's button, or before item 065 wrote `merged` rows), whose branch was kept and whose worktree is gone, turns from `done` to a `pending` entry, since nothing in the journal says it merged. That is a common path, not only old items. `pending` offers `close` with `--from-report` when `shipcraft report` shows its work merged (item 138; changed cases 5 and 6), and `shipmaster close <file> <project> <id> --pr=<n>` ends it in every case. The release text says so.
- L2: the entry's `answers` lists `retry` and `hold` (`answer_choices`, read: `pr_stage` takes both), and `shipmaster answer` takes a `retry` for it and says that `shipmaster queue starts it once` (run), but the queue never starts an item whose branch has no worktree (case 3). The same holds today for a `refused` or `failed` entry with a branch and no worktree (read: rule 4 lets the `retry` pass, then step 5 gives `branch_exists`). Case 3 does not check the answer's text, so a later item can refuse the `retry` there, or let the queue start it.
- L3: the entry's `next` text for `ok_end` says the command `removes its worktree`; here there is none until the command adds it back. The text is today's.
- L4: the gate ran on macOS only; CI's Linux job runs the cases.

## Pre-RED gate

- Anchor: fe04cfe
- Result: passed
- Cases: 14
- Product lines: 5
- Adversarial check: fe04cfe

The adversarial check: an in-run review by a second reviewer, of the repro, the scope and the first case before the GREEN, not of the finished gate. It asked to run the whole workspace with the one-line fix to find every locked case that asserts the old `done` (fact 4: eleven), to choose and test what a `retry` does on this state (choice 1, case 3), to prove the tail of case 1, the hand rerun, rather than leave it unrun behind a failing first assert (fact 9), to run wrong fixes (fact 5), to take the release from git rather than from the record (choice in the fix line), to edit the spec-05 bullet, and to state the pre-065 limit (L1) and that `pending` is empty on main (fact 3).

## Expected size

14 cases: 3 new and 11 changed in place (cases 4 to 14). The cap is 24. At RED, 7 fail (cases 1 to 7); the controls are cases 8 to 14.

Product lines, measured against main at fe04cfe, without tests and docs: 5 added and 5 removed (fact 8), 7 at the factor 1.36, far under the limit of 600. Tests: 470 added in the new file (its fixture copied from `change_not_pushed.rs`), and 43 added and 46 removed in the nine changed files.

The item needs no split.
