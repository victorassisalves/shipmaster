# Item 157: A merged, closed or moved PR never advises shipcraft pr

Lane: behavior
Area: run, resume, refusal
Branch: item/157-pr-state-next-lines
Fixes release: shipcraft-orchestrator-v0.1.0

This is a fix of shipped behavior: item 009 (PR 14, 3d1f4b6) gave step 5's refusals of a PR that is merged, closed or at another head choice 11's Next line, which says to run `shipcraft pr` on the branch again. The RED runs `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.1.0`, without `--reported-at`: the record gives only the date of the first report (2026-12-17, the reviews of items 147 and 151), and no commit pins its time.

Escape: E41 (POC-058), recorded as Shipcraft escape 41 (`.shipcraft/escapes/41.toml`), with its reproduction in `docs/escapes/repro/poc058-E41.md`.

What changes: the Next line of step 5's two refusals, `PR #<n> for <branch> is merged, not open` (or `closed`) and `PR #<n> head <x> is not HEAD <h> of <branch>`, fits the PR's state, and none of them sends the person to `shipcraft pr` on the branch (the repro's rule: a refusal's Next line names a step that is safe from the state the refusal names). After a merge or a close, `shipcraft pr` opens a second PR; when the PR's head is not HEAD, it can overwrite the PR's commit.

What does not change: each refusal's first line and Why line; every other refusal that uses choice 11's Next line (a failed `gh pr view`, no PR after `shipcraft pr`, a port error, no CI or review result, and the core's own stops of `stopped`), which keep it word for word; the wait's refusals of step 7 (L1); every state that does not refuse today, a PR merged at HEAD on a rerun among them (item 013 choice 9); exit codes and streams.

Order and release: any time. It needs no other item and no mechanical pre-item.

Status: draft by Claude, 2026-12-22, for the RED. The pre-RED gate ran the same day in a scratch clone of main at fe04cfe, as two commits on a branch: the RED, then the GREEN (facts below). "Run" means that gate, on macOS, with the core's port fakes; "read" means read in the code, not run. A second session rechecked it on main at 261abbf (after items 154 and 106): the RED and GREEN commits applied on top, the first case still fails on main as the escape says, and the whole workspace passes at GREEN (1,907 of 1,907).

- choice 1: one function, `state_next(id, branch, pr, head)` (private, in `crates/shipmaster-core/src/pr.rs`), gives the Next line from the PR's state and head; `Judge::found` calls it for its two step 5 refusals in place of `pr_next`. `pr_next` and its other callers do not change, nor does the local `next` that `found` passes to its later refusals.
- choice 2: four states, four lines. A PR merged at HEAD (a fresh run whose PR was merged between `shipcraft pr`'s exit and the read, a limit item 009 accepted) sends the person to run `shipmaster run` again, which on a rerun finds it merged at HEAD and ends the item (item 013 choice 9). A PR merged at another head keeps HEAD's work for a new item, then ends the item. A closed PR asks the person to decide: reopen it and run again, or start the item over. An open PR at another head is looked at first.
- choice 3: the merged and moved lines end the item with `shipmaster close <queue file> <project> <id> --pr=<n>`, the form item 147's `change_moved` uses, with the same placeholders, since the core has no queue file. Not `--from-report`, which the repro suggests: spec-04 says a merge with GitHub's button or from another machine is not in the record `shipcraft report` reads, and the repro's merge is made outside shipmaster; `--pr=<n>` is the person's word for a PR this refusal names. Both forms refuse while the item is checked out, so each line says to remove the item's worktree first.
- choice 4: the keep command of the merged line is item 147's, `git branch kept/<id>-<first 12 of h> <h>`.
- choice 5: `Judge` gains the item's id (`id: &str`), set at its four constructions (`resume`, `pr_steps`, the change path and `rerun_lost`) from the PR stage's own id.
- choice 6: the release is the first tag that holds item 009's merge (3d1f4b6, PR 14): `shipcraft-orchestrator-v0.1.0` (git: `git tag --contains 3d1f4b6`; it is the first tag). Item 013 (PR 20, 9a1cb58) brought the same refusals to a resumed run; the record names items 013 and 034 as the likely source, but the text was item 009's first.

Sources: `docs/escapes/repro/poc058-E41.md`; items 009 (choice 11, step 5), 013 (choice 9), 138 and 147 (`change_moved`); `docs/specs/spec-04-cli.md` (`shipmaster close`, `shipmaster pending`).

## Discovery card

- Problem:
  - An item's PR is merged or closed outside shipmaster, or someone pushes to its branch, and `shipmaster run <project> <item>` runs again. The refusal's Next line says to run `shipcraft pr` on the branch again and merge the PR yourself. After a merge or a close that opens a second PR; with a moved head it can overwrite the commit on the PR.
- Success signal:
  - Each of the three states gives a Next line that names a step safe from it, and no Next line of step 5 says to run `shipcraft pr` except to say never to run it now.
  - Every other refusal keeps choice 11's line word for word.
- Out of this item:
  - the wait's refusal of a new head (step 7), whose Next line says to run `shipcraft pr` to judge the new head (L1);
  - a failed read after `shipcraft pr`, whose choice 11 line is right when the PR may not exist (L2).
- Process:
  - RED: three new cases in two existing test files and two locked cases changed in place (below); no stub, no product file. It runs `cargo fmt` and clippy first, then the `--fix` command above.
  - GREEN: one commit. It stops above 600 measured product lines.
  - Once merged, the escape is closed with `shipcraft escape close 41 --suite crates/shipmaster-core/tests/run_resumable.rs --test a_rerun_that_meets_a_merged_or_closed_pr_never_advises_shipcraft_pr`.

## Measured for this item

Read and run at fe04cfe.

1. The cause, read: `Judge::found` (`crates/shipmaster-core/src/pr.rs`) sets `next = pr_next(branch)` and passes it to step 5's two refusals; `pr_next` is choice 11's line, `check gh pr view <branch> (...), fix what failed, then run shipcraft pr on <branch> again and merge the PR yourself`. `found` is reached from `pr_steps` (after this run's `shipcraft pr`), from `resume` (a rerun at the PR stage), from the change path of item 147 and from `rerun_lost` of item 136.
2. Which states refuse, read: on a rerun, `resume` ends the item when the PR is merged at HEAD with a merge commit, and waits when it is merged at HEAD with none; so a rerun refuses a merged PR only when its head is not HEAD. It refuses every closed PR and every open PR at another head. A fresh run refuses a PR merged at HEAD too, when the merge comes between `shipcraft pr`'s exit and the read.
3. The defect, run (RED 51f007e on fe04cfe): case 1 fails 5 runs out of 5, in its first row (merged at another head), with today's Next line; case 2 fails on the moved head, case 3 on the merged PR of a fresh run, and the changed cases 4 and 5 on their changed rows.
4. Two locked cases assert the old line: `invalid_initial_pr_and_head_refuse_before_statuses_with_quotes` (`crates/shipmaster-core/tests/run_pr.rs`, item 009 AC 6), subcases 0, 1, 2 and 6, and `resumed_pr_reuses_lookup_handles_merged_and_mechanical_without_sessions` (`crates/shipmaster-core/tests/run_resumable.rs`, item 013 AC 11), subcase 4. They change in place (below).
5. Two wrong fixes, run against the GREEN's tests. (a) One line for every state (the closed line) fails cases 1, 2, 3 and 4. (b) Only the merged lines fixed, closed and moved keeping `pr_next`, fails cases 1 (its closed row), 2, 4 and 5.
6. Run, the RED commit (51f007e, checked out alone): `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` pass; `run_pr.rs` gives 11 passes and 2 failures (cases 3 and 4), `run_resumable.rs` 8 passes and 3 failures (cases 1, 2 and 5).
7. Run, the GREEN commit (4b68284): the same checks pass; `run_pr.rs` gives 13 passes, `run_resumable.rs` 11. The whole workspace (`cargo nextest run --workspace`) gives 1,893 passes and no failure, the 3 new cases among them. The test files at the GREEN are those of the RED, byte for byte.
8. Product lines, run: the GREEN adds 31 lines and removes 2 under `crates/*/src` (`git diff --numstat fe04cfe`): `pr.rs` 30, `pr/rerun.rs` 1. At the factor 1.36 that is 42.

## Behavior

### `shipmaster-core`

Step 5 of `Judge::found` keeps its two refusals' first and Why lines. Their Next line is `state_next(id, branch, pr, head)`, with `<n>` the PR's number, `<x>` its head, `<h>` HEAD (the head the run judges), `<id>` the item and `<branch>` its branch:

| State | Next |
|---|---|
| merged, `<x>` = `<h>` | `run shipmaster run again: it finds PR #<n> merged at <h> and ends the item; never run shipcraft pr on <branch> now: it would open a second PR` |
| merged, `<x>` ≠ `<h>` | `PR #<n> was merged at <x>: if you want the work of HEAD <h> that it did not take, keep it with git branch kept/<id>-<first 12 of h> <h> for a new item; then remove the item's worktree and end the item with shipmaster close <queue file> <project> <id> --pr=<n>; never run shipcraft pr on <branch> now: it would open a second PR` |
| closed | `decide whether the item goes on: to go on, reopen PR #<n> (gh pr reopen <n>) and run shipmaster run again; else start the item over as AGENTS.md says; never run shipcraft pr on <branch> now: it would open a second PR` |
| open, `<x>` ≠ `<h>` | `look at PR #<n> first: its head <x> is not HEAD <h> of <branch>; if <x> holds work that <h> does not, put the two together by hand; once PR #<n> is merged, remove the item's worktree and end the item with shipmaster close <queue file> <project> <id> --pr=<n>; never run shipcraft pr on <branch> now: it can overwrite <x> or open a second PR` |

`<queue file>` and `<project>` are written as they stand, as item 147's lines write them.

### Docs

None. No spec, architecture record, README or CHANGELOG quotes these Next lines (`git grep` outside `crates` and `docs/items` finds only the repro); items 009 and 013 keep their history.

## Frozen interface

Nothing public changes. The tests call the core's existing entries with their port fakes, as today: `run_resumable` (through the file's `resume` helper) and the PR stage of a fresh run (through `run_pr.rs`'s `Fake::pr_run`), and compare the whole `Refusal` with `Refusal::new("shipmaster", what, why, next)`, its `next()` included. The four Next lines are the table above, with `shipmaster` as the program name (`me!()`), `<n>` 13, `<id>` 002, `<h>` `bbbb…` (40 `b`), `<x>` `cccc…` (40 `c`), the kept branch `kept/002-bbbbbbbbbbbb` and `<branch>` `item/002-rounds-and-sha`. The first and Why lines are today's:

```
PR #13 for item/002-rounds-and-sha is merged, not open      (or closed)
shipmaster waits for the merge only on an open PR whose CI and review it read

PR #13 head <x> is not HEAD <h> of item/002-rounds-and-sha
shipmaster reads CI and review only for the commit whose lock closed
```

## Acceptance criteria (countable)

New cases, in two existing test files of `shipmaster-core`, with their fixtures as they are.

1. `a_rerun_that_meets_a_merged_or_closed_pr_never_advises_shipcraft_pr` (`crates/shipmaster-core/tests/run_resumable.rs`): a rerun of item 002 at the PR stage (`resumed_pr(false)`, HEAD `<h>`), whose one PR read gives, per row, PR 13 merged at `<x>` with merge commit `M`, or closed at `<h>`. The refusal is exactly the row's first and Why lines with the merged (`<x>` ≠ `<h>`) or closed Next line above; with `never run shipcraft pr on <branch> now` taken out, the Next line holds no `shipcraft pr`; `shipcraft pr` and `statuses` are never called; the progress is the item's two lines. Reproduces E41: fails at RED, in its first row, with today's line.
2. `a_rerun_that_meets_a_moved_pr_head_never_advises_shipcraft_pr` (same file): the same rerun, whose PR read gives PR 13 open at `<x>`. The refusal is exactly the moved-head lines above; `shipcraft pr` and `statuses` are never called. Fails at RED.
3. `a_pr_merged_at_head_after_shipcraft_pr_sends_the_person_to_run_again` (`crates/shipmaster-core/tests/run_pr.rs`): a fresh run whose `shipcraft pr` exits 0 and whose PR read gives PR 13 merged at `<h>` with `M`. The refusal is exactly the merged lines with the merged-at-HEAD Next line; no `pr #` line, `shipcraft pr` called once, no `statuses`, no wait. Fails at RED.

| Boundary | Cases |
|---|---|
| The repro: a rerun meets a merged or closed PR | 1 |
| A rerun meets a PR at another head | 2 |
| A PR merged at HEAD (a fresh run only) | 3 |
| A fresh run's merged, closed and moved PR, and the failed reads that keep choice 11's line | 4 |
| A rerun's closed PR among the other PR answers | 5 |

### Locked cases changed in place

4. `invalid_initial_pr_and_head_refuse_before_statuses_with_quotes` (`run_pr.rs`, item 009 AC 6): the `remedy` of subcases 0 and 6 (open at `<x>`), 1 (closed) and 2 (merged at `<h>`) becomes the new line of its state, from a new helper `state_next(n)` at the file's end, with the comment `// Item 157 (E41): a merged, closed or moved PR never sends the person to shipcraft pr on the branch.`; subcases 3 and 5 (`gh pr view failed`) keep `next()`, choice 11's line, and subcase 4 its after-the-branch line. Nothing else in the case changes. Fails at RED, passes at GREEN.
5. `resumed_pr_reuses_lookup_handles_merged_and_mechanical_without_sessions` (`run_resumable.rs`, item 013 AC 11): subcase 4's Next line (closed at `<h>`) becomes the closed line above, with the comment `// Item 157 (E41): a closed PR never sends the person to shipcraft pr.`. Nothing else changes; its merged subcases 2 and 3 (merged at HEAD) still end or wait. Fails at RED, passes at GREEN.

### Locked cases the change could affect

None other changes: the whole workspace passes at the GREEN (fact 7). The closest, as they are: `run_pr.rs` AC 5 (no PR after `shipcraft pr`, failed reads) and AC 7 (the wait's refusals), `run_rerun.rs` (`a_pr_that_changed_meanwhile_is_not_rerun_again`, which checks only the first line), `run_change.rs` (item 147's refusals, and its closed PR's first and Why lines), `resume_merged.rs` (a PR merged at HEAD ends the item) and every file whose `pr_next()` helper checks choice 11's line on other refusals.

## Limits and open points for later items (not tested here)

- L1: the wait's refusal `PR #<n> has a new head <x> while shipmaster waited` (step 7, item 009 AC 7) still says to run `shipcraft pr` on the branch to judge `<x>`; HEAD of the branch is not `<x>`, so that step has the moved-head risk too. The repro does not name it; it is the next item of this family.
- L2: a failed `gh pr view` or no PR after `shipcraft pr` keeps choice 11's line, which tells the person to check `gh pr view` first; once that read shows a merged or closed PR, the line's `shipcraft pr` is the same risk. It needs the PR's state, which that refusal does not have.
- L3: the closed line's `start the item over as AGENTS.md says` names no command, as the wait's closed refusal (item 009 AC 7) does not.
- L4: `<queue file>` and `<project>` are placeholders, as in item 147's lines; `shipmaster pending` names the real command for an entry it can close (item 138).
- L5: the merged and moved lines say to remove the item's worktree before `shipmaster close`, as item 147's lines and the queue's merged refusal do; in the main lane (no `--worktree`, the repro's own command) there is no worktree, and the person switches the checkout off the item's branch instead, since `close` refuses while the item is checked out. The line does not say so.
- L6: the gate ran on macOS only, with the core's fakes; no case runs the binary. CI's Linux job runs the cases.

## Pre-RED gate

- Anchor: fe04cfe
- Result: passed
- Cases: 5
- Product lines: 31
- Adversarial check: fe04cfe

The adversarial check: an in-run review by a second reviewer, of the repro, the scope and the first cases before the GREEN, not of the finished gate. It asked to check which states reach the refusal on a rerun (a PR merged at HEAD does not: fact 2, so case 1's merged row is at another head and case 3 covers merged at HEAD on a fresh run), to keep every other `pr_next` caller's text, to choose the close command's form deliberately (choice 3), and to run wrong fixes: one line for every state, and a fix of one state only, each fails cases (fact 5). The first RED's case 1 asserted that the Next line holds no `run shipcraft pr on`, which the right line holds in `never run shipcraft pr on <branch> now`; the GREEN found it, and the RED commit was made again with that phrase taken out before the check. A second look at the draft corrected the items it names (choice 11 and step 5 are item 009's, PR 14), searched the docs outside the items for the old lines (none, so no doc edit), ran `cargo fmt --check` and clippy again on the RED commit made again, and added L5 for the main lane.

## Expected size

5 cases: 3 new and 2 changed in place (cases 4 and 5). The cap is 24. At RED, all 5 fail; the controls are the rows of case 4 that keep choice 11's line (subcases 3 and 5) and its after-the-branch line (subcase 4).

Product lines, measured against main at fe04cfe, without tests and docs: 31 added and 2 removed (fact 8), 42 at the factor 1.36, far under the limit of 600. Tests: 75 added and 1 removed in `run_resumable.rs`, 41 added and 1 removed in `run_pr.rs`.

The item needs no split.
