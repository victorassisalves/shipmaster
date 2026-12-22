# Item 156: A refused run leaves no run lock and no journal

Lane: behavior
Area: core, journal, run, refusal
Branch: item/156-refusal-before-the-lock
Fixes release: shipcraft-orchestrator-v0.2.0

This is a fix of shipped behavior: item 012 (PR 18) takes the run lock and opens the journal before the checkout's checks, so a refusal of those checks leaves both files behind. The RED runs `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.2.0 --reported-at 2026-12-11T18:11:44-03:00`.

Escape: E42 (POC-058), recorded as Shipcraft escape 42 (`.shipcraft/escapes/42.toml`), with its reproduction in `docs/escapes/repro/poc058-E42.md`.

What changes: in the main lane (no `--worktree`), `shipmaster run <project> <item>` refused by one of the checkout's checks (another branch checked out, a tree with changes, the item file not committed, open locks, the item's branch already there) writes nothing: no `<git dir>/orq/run.lock`, no `<common dir>/orq/journal.jsonl` and no `orq` folder that were not there before, and the files of an earlier run stay byte for byte. Today it creates both files first (spec-06 point 2: a refusal before any write leaves nothing).

What does not change: every refusal's text, exit code and stream; the order and texts when another run holds the run lock, or when an earlier run left a live session (that run or that session is still named, not the state of its checkout); every run that passes the checks, which takes the lock, opens the journal and reads the checks again under the lock exactly as today; `--dry-run`; the `--worktree` lane.

Order and release: any time. It needs no other item and no mechanical pre-item.

Status: draft by Claude, 2026-12-22, for the RED. The pre-RED gate ran the same day in a scratch clone of main at a298ce8, as two commits on a branch: the RED, then the GREEN (facts below). "Run" means that gate, on macOS, with real git and fakes of `shipcraft`, `codex` and `claude`; "read" means read in the code, not run. A second session rechecked it on main at 261abbf (after items 154 and 106): the RED and GREEN commits applied on top, the first case still fails on main as the escape says, and the whole workspace passes at GREEN (1,910 of 1,910).
- choice 1: the checks move, the lock does not. Before the run lock, when no run holds it, `locked` runs the first reads once: for `shipmaster run`, item 013's session probe (step 5) and then `checkout_in` (step 6), reads that change nothing; under the lock both run again where they are today. So a run that passes the first read is judged under the lock as before, and the lock still keeps two runs out of one checkout.
- choice 2: the first read happens only when the lock port knows, without writing, that no run holds the lock. Else a second run started beside a live one would be told to switch back to `main` or to clean the live run's tree, which is wrong advice; with the probe it is still told that another run holds the checkout (case 3).
- choice 3: the port that knows is `RunLock::free`, a new trait method with a default of `false` ("cannot tell": the checks stay under the lock, as today). The journal adapter answers it with item 028's probe of `run.lock` (`probe_run_lock`), which opens nothing for writing and creates nothing: `free` is `false` only when the probe names a holder. A `run.lock` the probe cannot read (no `orq` folder, `orq` a file, a link, not a regular file) is one no run holds, since `acquire` refuses it too; then the checks come first and, when they pass, `acquire` gives today's refusal. The default keeps every core test fake, and its call log, as it is: `JournalPorts` and its constructor do not change.
- choice 4: the fix is in the core's `locked`, which all three entries share (`run_journaled`, `run_resumable`, `run_with_fixes_events`); each passes its first reads as a closure: `run_journaled` only `checkout_in` with `false`, the two resumable entries `first_reads` (the session probe, then `checkout_in` with `true`), as their own later calls do. The app and the CLI do not change.
- choice 5: the release is the first tag that holds item 012's merge (e20a338, PR 18): `shipcraft-orchestrator-v0.2.0` (git: `git tag --contains e20a338`, and v0.1.0 does not contain it). The time of the first report is the commit time of cedf490, which added item 067's limit L12 to its contract on main (git: `git log -S"L12: spec-06 point 2"`); the repro record gives only the date, 2026-12-11.
- choice 6: the session probe comes into the first reads so that a live session left by a run that died is still named before the checkout: that session is on its item's branch, and `checkout_in` alone would tell a run of another item to switch back to `main` under it (case 6). A probe that fails in the first reads is passed over, not refused: the probe runs again under the lock and gives today's refusal there (case 5 has `orq` a file, which makes the probe fail).

Sources: `docs/escapes/repro/poc058-E42.md`; spec-06 point 2; items 012, 013, 028, 059, 067 (L12) and 068; `docs/specs/spec-04-cli.md`.

## Discovery card

- Problem:
  - In a project's main checkout with an uncommitted change, `shipmaster run <project> <item>` refuses (the working tree has changes) but has already created `<git dir>/orq/run.lock` and `<common dir>/orq/journal.jsonl`. spec-06 point 2 says a refusal before any write leaves nothing.
  - When `<git dir>/orq` cannot be made (a file sits there), the refusal names the run lock and hides the real cause, the dirty tree.
- Success signal:
  - Each refusal of the checkout's checks in the main lane leaves no `orq` folder in a repository that had none, and an earlier run's `run.lock` and journal byte for byte.
  - A run lock held by another run is still named first; a clean run still takes the lock and writes its rows as today.
- Out of this item:
  - the `--worktree` lane, whose refusals inside the worktree come after its own lock and journal (L1);
  - the `git status` read's own effect on the index (item 067).
- Process:
  - RED: one new test file and three locked cases changed in place, in two older files (below); no stub, no product file. It runs `cargo fmt` and clippy first, then the `--fix` command above.
  - GREEN: one commit. It stops above 600 measured product lines.
  - Once merged, the escape is closed with `shipcraft escape close 42 --suite crates/shipmaster-cli/tests/run_refusal_writes_nothing.rs --test dirty_tree_refusal_leaves_no_run_lock_and_no_journal`.

## Measured for this item

Read and run at a298ce8.

1. The cause, read: `locked` (`crates/shipmaster-core/src/pr/journaled.rs`) runs `dry_run`, reads the git dir, then takes the run lock (`ports.lock.acquire`, which makes `<git dir>/orq` and `run.lock`, `crates/shipmaster-adapter-journal/src/lib.rs`), then calls the body; the body opens the journal (`open_journal`, which makes `<common dir>/orq/journal.jsonl`), then the session probe, then `checkout_in` (`crates/shipmaster-core/src/lib.rs`), whose refusals are the before-the-branch ones. `shipmaster run` without `--worktree` reaches it through `run_with_fixes_events`.
2. The defect, run (RED a20b605 on a298ce8): case 1 at a298ce8 fails 5 runs out of 5, on its first file assertion ("the refusal left the run lock"); the refusal's three lines are today's. Case 2 fails in each of its 4 rows, each leaving `journal.jsonl` and `run.lock`. Case 5 fails: main refuses with `the run lock cannot be taken` (`File exists (os error 17)`) where the dirty-tree refusal is expected.
3. The three controls, run at a298ce8: case 3 passes (main takes the held lock's refusal before any read of the checkout), case 4 passes (an empty `run.lock` is emptied again and the journal is opened for append, so the bytes stay), and case 6 passes (main reads the session probe before the checkout).
4. A locked case asserts the defect: `existing_branch_and_dirty_resume_have_exact_refusals_and_close_only_once` (`crates/shipmaster-cli/tests/run_resume.rs`, item 013) calls `empty_lock` after the refusal `branch ... already exists, and main is checked out`, which reads `<git dir>/orq/run.lock`; at the GREEN that file is not made, and the case failed with `NotFound` in the gate's first workspace run. It changes in place (below).
5. Two more locked cases assert the old order: `symlinked_run_lock_refuses_the_run_and_keeps_the_outside_file` and `symlinked_journal_refuses_the_run_and_creates_nothing_outside` (`crates/shipmaster-cli/tests/run_symlinked_writes.rs`, item 068). Their shared `prepare` leaves an untracked `notes.txt`, so today the run takes the lock and opens the journal, meets the link and refuses before the checkout's checks are read. At the GREEN the dirty tree refuses first and the link is never reached: both failed in the gate's first workspace run, on the dirty-tree refusal where the link's is expected. They change in place (below).
6. Not changed: `run_post_checkout_hook.rs` (item 059) accepts an empty journal after its refusal, which item 067's L12 points at. Its refusals come after `git switch -c` or `git worktree add -b` failed, a write step past the checks, so the lock and the journal are still taken before them. It passes at the GREEN unchanged.
7. Two wrong fixes, run. (a) On the gate's first GREEN (b below), `free` always `true` (the checks before the lock, without the lock's probe) fails case 3 alone of the five cases it had, with `shipmaster refused: shipmaster run starts from main, and item/901-readme-word is checked out` where the held lock's refusal is expected; item 012's held-lock case in `run_journal.rs` passes under it (its second run is on the same item's branch, which the first read lets through), so case 3 is the only guard of choice 2. (b) The gate's first GREEN, `checkout_in` alone before the lock, fails case 6 with the same first line where the live session's is expected; with the session probe refused on its error, case 5 fails with `shipmaster refused: session file failed`.
8. Run, the RED commit (a20b605 on a298ce8): `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` pass; of the test files of the cases, `run_refusal_writes_nothing.rs` gives 3 passes (cases 3, 4 and 6) and 3 failures (cases 1, 2 and 5), `run_resume.rs` 5 passes and 1 failure (case 7), `run_symlinked_writes.rs` 3 passes (cases 8 and 9 among them).
9. Run, the GREEN commit (713e66a): the same checks pass, and the six files of the cases and the closest (`run_refusal_writes_nothing.rs`, `run_resume.rs`, `run_symlinked_writes.rs`, `run_post_checkout_hook.rs`, `run_write_set.rs`, `run_journal.rs`) pass. The whole workspace (`cargo nextest run --workspace`) gives 1,891 passes and no failure, the 6 new cases among them. A first workspace run under `cargo test`, at an earlier GREEN and before cases 8 and 9 changed, failed those two (fact 5) and once `a_deadline_listing_apply_conflicts_stays_a_git_diff_timeout` of the git adapter, a timing case this item does not touch, which passed alone and in the nextest run. The test files at the GREEN are those of the RED, byte for byte.
10. Product lines, run: the GREEN adds 47 lines and removes 5 under `crates/*/src` (`git diff --numstat a298ce8`): the core 37 added (`pr/journaled/resumable.rs` 17, `pr/journaled.rs` 13, `journal.rs` 5, `pr/journaled/resumable/fixes.rs` 2), the journal adapter 10. At the factor 1.36 that is 64.

## Behavior

### `shipmaster-core`

`RunLock` gains one provided method:

```rust
/// `true` only when this port knows, without writing anything, that no run holds the lock in
/// `git_dir`. A port that cannot tell keeps the default, `false`.
fn free(&self, _git_dir: &Path) -> bool { false }
```

`locked` takes `first: impl FnOnce(&Plan, &Path) -> Result<C, Refusal>` after `ports`. After step 2 (the git dir) and before step 3 (the run lock), when `ports.lock.free(&git_dir)` is `true`, it calls `first(&plan, &git_dir)` and returns its refusal, if any; its result is dropped. Steps 3 to 8 do not change, the session probe and `checkout_in` under the lock included.

- `run_journaled` passes `checkout_in(plan, base, vcs, false)`.
- `run_resumable` and `run_with_fixes_events` pass `first_reads` (new, private, in `pr/journaled/resumable.rs`): the session probe on the git dir, whose `Ok(Some(live))` gives `live_refusal(&live)` (an error or `Ok(None)` goes on), then `checkout_in(plan, base, vcs, true)`.

### `shipmaster-adapter-journal`

`impl RunLock for JournalFiles` gets `free`: `!matches!(probe_run_lock(git_dir), Ok(Some(_)))`. `probe_run_lock` does not change.

### Docs (the GREEN's edits)

- `docs/specs/spec-06-environment-contract.md`, point 2, its Enforced by line gains at its end: `Item 156 (E42) moves the checkout's checks of the main lane before the run lock and the journal, when no run holds the lock.`
- `docs/specs/spec-04-cli.md`, "What shipmaster writes": the entries for `<G>/orq/journal.jsonl` and `<D>/orq/run.lock` gain, inside their parentheses after `item 012`, `; not on a refusal of the checkout's checks in the main lane, item 156`.

## Frozen interface

Product: `RunLock::free(&self, git_dir: &Path) -> bool`, a provided method with the default `false`, in `crates/shipmaster-core/src/journal.rs`. Nothing else public changes. The tests call no product item: they run the binary (`env!(concat!("CARGO_BIN_EXE_", me!()))`) with `run <project> <item>` and read the files under `<project>/.git/orq`.

The texts they check are today's, on stderr, exit 1, stdout empty, three lines:

```
shipmaster refused: the working tree has changes
Why: shipmaster commits every change the RED session leaves, so the tree must be clean before it starts (1 changed path(s), the first notes.txt)
Next: commit the changes (the item file included) or stash them on main, then run again
```

and the first lines `shipmaster refused: a session of an earlier shipmaster run may still run (process group <pid>)`, `shipmaster refused: shipmaster run starts from main, and elsewhere is checked out`, `shipmaster refused: item file docs/items/item-903-new-word.md is not committed on main`, `shipmaster refused: open locks on main: .shipcraft/locks/old.json`, `shipmaster refused: branch item/002-rounds-and-sha already exists, and main is checked out` and `shipmaster refused: another shipmaster run holds this checkout (pid <pid>, item 901, since 2026-12-22T10:00:00.000Z)`.

## Acceptance criteria (countable)

All new cases in `crates/shipmaster-cli/tests/run_refusal_writes_nothing.rs` (new). The fixture: a git repository `project with spaces` on `main` with one commit holding `.shipcraft.toml`, `docs/items/item-002-rounds-and-sha.md`, `docs/items/item-901-readme-word.md`, the two briefs and `README.md`; a fake `shipcraft` that prints `shipcraft: branch main` and `shipcraft: open locks: none` for `status`; fake `codex` and `claude` that record a call and exit 97 (no case may call them); the write-set snapshot of item 067 around each run.

1. `dirty_tree_refusal_leaves_no_run_lock_and_no_journal`: an untracked `notes.txt`; `run <project> 002` gives the exact three lines above, and afterwards `.git/orq/run.lock`, `.git/orq/journal.jsonl` and `.git/orq` do not exist; `main` is still checked out. Reproduces E42: fails at RED, on the run lock.
2. `each_refusal_before_the_branch_leaves_nothing`: one fresh repository per row, exit 1, three lines with the first line given above, and no `.git/orq` afterwards. Fails at RED, in each row.

   | Row | Set up | Item |
   |---|---|---|
   | other branch | `git switch -c elsewhere` | 002 |
   | item file not committed | `docs/items/item-903-new-word.md` written and listed in `.git/info/exclude` | 903 |
   | open lock | `shipcraft status` prints `shipcraft: open locks: .shipcraft/locks/old.json` | 002 |
   | branch exists | `git branch item/002-rounds-and-sha` | 002 |
3. `a_held_run_lock_is_named_before_the_checkout_is_read`: the test process holds an exclusive lock on `.git/orq/run.lock` with the holder line of item 901 and its own pid, with `item/901-readme-word` checked out and `README.md` changed; `run <project> 002` gives the held refusal's first line above, `run.lock` keeps its bytes, and no journal is made. Control: passes at RED.
4. `an_earlier_runs_files_are_left_as_they_were`: an empty `run.lock` and a journal holding `fixtures/journal-real.jsonl`; with an untracked `notes.txt`, the dirty-tree refusal leaves the folder's names and bytes as they were. Control: passes at RED.
5. `the_dirty_tree_is_refused_before_the_run_lock_is_made`: `.git/orq` is a regular file; with an untracked `notes.txt`, the refusal is the dirty-tree one and the file keeps its bytes. Fails at RED (the run lock cannot be taken). A GREEN that makes the files and removes them afterwards fails here too, and so does one that refuses on the session probe's error before the lock.
6. `a_live_session_is_named_before_the_checkout_is_read`: `item/901-readme-word` checked out, `/bin/sleep 300` started by the test in its own process group, and `.git/orq/session.json` holding `{"v":1,"phase":"red","pgid":<its pid>}`; `run <project> 002` gives three lines whose first is `shipmaster refused: a session of an earlier shipmaster run may still run (process group <pid>)`. The test kills the sleep afterwards. Control: passes at RED.

| Boundary | Cases |
|---|---|
| The repro: a dirty tree | 1 |
| Each other check of the checkout | 2 |
| Another run holds the lock | 3 |
| An earlier run's files | 4 |
| The lock's folder cannot be made | 5 |
| A live session left by a dead run | 6 |
| Locked cases that asserted the old order | 7, 8, 9 |

### Locked cases changed in place

7. `existing_branch_and_dirty_resume_have_exact_refusals_and_close_only_once` (`crates/shipmaster-cli/tests/run_resume.rs`, item 013): after its first refusal (`branch item/901-readme-word already exists, and main is checked out`), the line `empty_lock(&c);` becomes `assert!(!c.project.join(".git/orq").exists());`, with the comment `// Item 156: a refusal before the branch leaves no run lock and no journal.` Nothing else in the case changes; its resumed part writes the journal itself before its runs. Fails at RED (the assertion), passes at GREEN.

In `crates/shipmaster-cli/tests/run_symlinked_writes.rs` (item 068), the shared `prepare` no longer writes the untracked `notes.txt`; in its place the comment `// Item 156: the tree is clean, so the checkout's checks pass before the run lock; the link is what refuses the run, and a fake that ran would show a run past it.` Nothing else changes in the file. With a clean tree the checks pass, so the link is still what refuses the run, with item 068's exact texts; a GREEN that let the run past the link would call a fake and fail on `ran`.

8. `symlinked_run_lock_refuses_the_run_and_keeps_the_outside_file`: as today, with the clean tree. Passes at RED and at GREEN; with the old `prepare` it fails at GREEN (fact 5).
9. `symlinked_journal_refuses_the_run_and_creates_nothing_outside`: as today, with the clean tree. Passes at RED and at GREEN; with the old `prepare` it fails at GREEN (fact 5).

The file's third case, `symlinked_queue_folder_refuses_orq_queue_and_orq_run_queue`, shares `prepare` and runs with the clean tree too; it refuses at the queue folder before any checkout read, and passes at RED and at GREEN.

### Locked cases the change could affect

None other changes: the whole workspace passes at the GREEN (fact 9). The closest, as they are: `run_post_checkout_hook.rs` (fact 6), `run_write_set.rs` (item 067; its main-lane case now runs without the lock and the journal, which its snapshot allows either way), `run_journal.rs` (item 012: a clean run takes the lock and writes its rows; a second run beside a live one gets the held refusal), the other cases of `run_resume.rs` (a dirty tree on the item's own branch still resumes and gets item 013's refusal), and in the core every test that fakes `RunLock`, whose fakes keep the default `free` and so their call logs.

## Limits and open points for later items (not tested here)

- L1: the `--worktree` lane is not changed. Its refusals inside the worktree come after that worktree's own run lock and the common journal, as today; its main checkout's refusals (choice 4 of item 017) take no lock.
- L2: the session probe now runs twice when no run holds the lock, before the lock and again under it; between the two a session can end or start. Only a run's own sessions write `session.json`, under that run's lock, so the first read sees what a run that died left.
- L3: between the probe and `acquire` another run can take the lock; the first read then judges a checkout that run may be changing, and a refusal from it can name that run's branch or tree instead of the held lock. Under the lock nothing changes. The window is the time of a few git reads.
- L4: a held lock whose holder line is not written yet (a run between `try_lock` and its write) reads as free to the probe, as it does for `shipmaster status`; L3 applies.
- L5: a refused run no longer opens the journal, so it no longer prints the journal's skipped-line notices or item 145's carried-answer lines before the checkout's refusal. The next run that passes the checks prints them.
- L6: the gate ran on macOS only. CI's Linux job runs the cases.

## Pre-RED gate

- Anchor: a298ce8
- Result: passed
- Cases: 9
- Product lines: 47
- Adversarial check: a298ce8

The adversarial check: an in-run review by a second reviewer, of the repro, the design and the first four cases before the GREEN, not of the finished gate. It asked for case 5 (a GREEN that makes the files and removes them passes cases 1 to 4) and for case 3's lock probe to be a design choice; both are in. A second look at the draft found that a live session left by a dead run would get the checkout's refusal instead of its own; that gave choice 6 and case 6. The wrong fixes of fact 7 fail cases 3, 5 and 6. The gate's whole-workspace runs found the three locked cases of facts 4 and 5, which the contract changes in place.

## Expected size

9 cases: 6 new (3 of them controls, cases 3, 4 and 6) and 3 changed in place (cases 7 to 9). The cap is 24. At RED, 4 fail (cases 1, 2, 5 and 7).

Product lines, measured against main at a298ce8, without tests and docs: 47 added and 5 removed (fact 10), 64 at the factor 1.36, far under the limit of 600. Tests: 300 lines in one new file; in older files, 2 added and 1 removed in `run_resume.rs`, 2 added and 1 removed in `run_symlinked_writes.rs`. Docs: 2 changed lines in two specs.

The item needs no split.
