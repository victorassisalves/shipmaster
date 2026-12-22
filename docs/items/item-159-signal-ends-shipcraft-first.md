# Item 159: A group signal that kills shipcraft red is an interrupt

Lane: behavior
Area: run, shipcraft
Branch: item/159-signal-ends-shipcraft-first
Fixes release: shipcraft-orchestrator-v0.43.0
Escape: E38 (POC-058)

This is a fix of shipped behavior: since item 081, a SIGINT, SIGTERM or SIGHUP sent to the whole process group while a long-class `shipcraft` call runs can end the RED attempt `refused`. Item 096 meant to close that race and did not. The RED runs `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.43.0`. The release is the first tag that holds both item 081 (c3bd6d2) and item 096 (7a0141c). There is no `--reported-at`: the record gives only the day the CI failure was seen, 2026-12-15, with no time, and git holds none.

What changes:
- A long-class `shipcraft` call (`red`, `red --fix`, `red --redo`, `pr`, `check`) whose child ended by SIGHUP, SIGINT or SIGTERM waits up to `SIGNAL_GRACE` (2 s) for the run's cancel. If the cancel is set within that time, or was set already, the call returns `Cancelled`, as a call cancelled before it starts does. The run then ends the attempt `interrupted` and exits 128 + the signal's number with the interrupted refusal (items 008 and 096).
- If no cancel comes within the bound, the call ends as today: `shipcraft red failed`, `Why: ended by a signal; stderr: ...`, exit 1, and a `refused` end row.
- Any other end is read at once, as today: exit 0, exit 1 with or without a refusal, another exit code, or a child ended by another signal, for example SIGKILL.

Order and release: any time. It needs no other item, and no mechanical pre-item.

Status: draft by Claude, 2026-12-22. The pre-RED gate ran the same day in a scratch clone of main at a33f189, and ran again on main at 261abbf after a review: the RED, then the GREEN that reads the signal through `shipmaster_platform::exit_signal`, with every case as below. "Run" below means that gate, on macOS only, with real git and fakes of `shipcraft` and the agents. "Read" means read in the code, not run.

- choice 1: the cause. A group signal reaches the run and its child `shipcraft red` at about the same time. The fake child dies from it at once. The run reads its own copy in a signal handler that sets the cancel flag. When the run's thread reaps the child and writes the RED end row before that handler runs, the row is `refused`: the journal drops a row only once the cancel is set (item 096, choice 3), and `end_open_attempt` then finds no open attempt. Long-class calls get no cancel while they run (item 078, choice 7), so nothing else stops the run's thread from taking that step.
- choice 2: the fix is in the shipcraft adapter, in the one function every long-class call goes through (`ShipcraftCli::output`). A child ended by one of the three signals `shipmaster run` watches is the only case where the run's own copy of a group signal can still be on its way. So only that end waits, and only when the adapter has a cancel (`with_cancel` or `with_stop`). The wait returns as soon as the cancel is set, and at once when it is set already. A cancelled call returns `Cancelled` under `with_cancel`, and parks under `with_stop`, as today's cancelled calls do.
- choice 3: the bound is 2 s. On main the run wrote the `refused` row within milliseconds of the child's end (fact 3). The first case sends the run's copy of the signal 200 ms after the child's. On a loaded CI runner `thread::sleep` can take longer than asked, so the bound is ten times the gap. A child that a signal ended alone, with no cancel to follow, costs 2 s more before the refusal. That refusal ends the run, so the wait is not noticed.
- choice 4: a child that catches the signal and then exits 1 is read at once, as today (case 9, L1). Waiting on every exit 1 would delay every refusal of `shipcraft red` by the bound.
- choice 5: the first case makes the race deterministic by its order: it sends the signal to the fake `shipcraft` first, then to the run 200 ms later. A true group signal cannot be ordered from outside the process; item 096 found that a fake which only delays its own death makes the race pass every time (item 096, decision (j)). This order is the one the escape describes: the child is ended first, and the run reads its own copy later.

Sources: items 008, 078 (choice 7), 081 and 096 (choice 3, fact 10, decision (j), criterion 18); `docs/escapes/repro/poc058-E38.md`; spec-04's rule that a SIGINT, SIGTERM or SIGHUP during a step ends that attempt with the journal end row `interrupted`.

## Discovery card

- Problem:
  - A person presses Ctrl-C while `shipmaster run` runs `shipcraft red`. Sometimes the journal says the RED attempt was `refused`, not `interrupted`. `shipmaster queue` reads `(Refused, Red)` as a hold for a person, not as a run to resume. CI saw it once in 20 runs of item 096's case, on a docs-only PR.
- Success signal:
  - When `shipcraft red` ends by the group signal before the run reads its own copy, the RED end row is `interrupted`, the exit code is 128 + the signal's number, and stderr is the interrupted refusal, in every run.
  - A `shipcraft red` that a signal ended alone is still refused, as today.
- Out of this item:
  - the same race in other child steps: git, gh, `shipcraft status`, the agent session (L2);
  - a `shipcraft` that catches the signal and exits with a code (L1).
- Process:
  - RED: one new test file and four cases added to one older one. The stub is the constant `SIGNAL_GRACE`. It runs `cargo fmt` and clippy first, then the `--fix` command above.
  - GREEN: one commit. It stops above 600 measured product lines.
  - Once merged, the session that runs the item closes the escape: `shipcraft escape close 38 --suite crates/shipmaster-cli/tests/run_interrupt_group_lock.rs --test a_group_sigint_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted`.

## Measured for this item

Facts 1 to 6 were read and run at a33f189; facts 7 and 8 at 261abbf.

1. The repro: item 096's case `a_group_sigint_during_shipcraft_red_ends_the_red_attempt_interrupted` sends SIGINT to the run's whole group while the fake `shipcraft red` sleeps, 20 times. On PR 188's CI run on Linux, 1 of the 20 RED end rows was `refused`. Run here on macOS, it gave `interrupted` in 20 of 20, before and after the fix.
2. The first case on main, run five times by itself: it failed 5 of 5, each time with the RED end row `refused` where `interrupted` is right. The run exited 1 with `shipmaster refused: shipcraft red failed` and `Why: ended by a signal; stderr:`. The SIGTERM and SIGHUP cases failed the same way.
3. On main, with case 4's order (the signal to the fake alone), the run had exited 57 to 59 ms after the signal, in three runs; the `refused` row is written before that exit. In the first case on main the run's exit came 210 to 213 ms after the fake's signal, just after the run's own copy. So the 200 ms gap of the first case is above main's time, and the 2 s bound ten times the gap.
4. The CI failure differs from the first case in one way: there the run's exit 130 and its stderr were right, and only the row was wrong, because the handler ran before `main` picked the refusal. In the first case the handler runs 200 ms later, so on main the exit code and stderr are wrong too. The row is the case's first assertion, so it fails the way the record says.
5. Where the row comes from: the core's `red_session` calls `ports.red.red()` (or `red_fix`). The adapter's `run_red` gets the child's end from `output`, and `None` as the exit code becomes `Failed` with `ended by a signal; stderr: ...`. The core turns that into the refusal, and the journal (`JournalFiles::append`) writes the `refused` end row, since the cancel is not set yet.
6. `red --redo`, `pr` and `check` go through the same `output(.., long: true)`. `status` and `report --json` are short-class calls with the cancel, so the runner already returns `Cancelled` for them once the flag is set.
7. At the RED, 5 of the 9 cases fail (1, 2, 3, 5 and 6), each for the reason its case gives (the row `refused` for 1 to 3, `Failed` for 5 and 6), and the controls 4, 7, 8 and 9 pass. At the GREEN all 9 pass, the first case passed 5 of 5 by itself, and the shipcraft adapter's 76 cases pass. The gate's commits in its scratch clone: the RED d4c1f78 and the GREEN 8a3b3a9, on 261abbf.
8. The whole workspace suite, rerun in a review on main at 261abbf with the RED and the GREEN on top (`cargo nextest run --workspace --locked --no-fail-fast`, `SHIPMASTER_SESSION` and `ORQ_SESSION` unset): the gate's GREEN, which read the signal with `std::os::unix::process::ExitStatusExt` in the adapter, failed one locked case, `shipmaster-arch`'s `only_the_support_layer_holds_os_specific_code` (ADR-011: only the support layer uses `std::os`), and passed the other 1,912. The gate's own first run had missed it, and its three failures of `pending.rs`, `status.rs` and `status_merged.rs` did not come back (all three pass at 261abbf). With the signal read through `shipmaster_platform::exit_signal` instead, `os_specific`, `run_interrupt_group_lock`, `shipcraft_signalled`, `shipcraft_cancelled` and `shipcraft_deadline` pass, and so do `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`; that GREEN adds 36 lines over the RED's 4. The gate then ran again on 261abbf with that GREEN: the whole workspace passed 1,913 of 1,913, `os_specific` among them, and `cargo fmt --check` and clippy passed.
9. The installed `shipcraft` is a native program with no signal handler library in it (read: no `ctrlc` or `signal-hook` in its strings), so a group SIGINT ends it by the signal, the end this item waits on. Not run against a real `shipcraft red`.

## Behavior

`ShipcraftCli`'s long-class calls end so:

1. The child exits, or ends by a signal, and the runner returns its output (as today).
2. New: the adapter has a cancel, and the child ended by SIGHUP (1), SIGINT (2) or SIGTERM (15). The adapter reads the cancel every 10 ms for up to `SIGNAL_GRACE`, starting at once. If it is set, the call ends as a cancelled call: `Cancelled { what, detail: "cancelled" }` under `with_cancel`, a park under `with_stop`. If it is not set by then, go on to step 3.
3. The output is read as today: the lock path, a refusal, or `Failed` with its detail.

The signal that ended the child is read through `shipmaster_platform::exit_signal`, not `std::os` in the adapter: `shipmaster-arch`'s `os_specific` case (ADR-011) refuses `std::os` outside the support layer.

A run with no cancel, such as `shipcraft` adapters built without `with_cancel` or `with_stop`, never waits.

### Docs (the GREEN's edit)

None. The escape's record and its README row are updated when the escape is closed after the merge.

## Frozen interface

New public name, in `shipmaster-adapter-shipcraft`:

```rust
/// Item 159: how long a long-class call whose child ended by SIGINT, SIGTERM or SIGHUP waits
/// for the run's cancel before it reads that end as the child's own failure.
pub const SIGNAL_GRACE: std::time::Duration = std::time::Duration::from_secs(2);
```

The GREEN does not change its value. Everything else the tests call exists today: `ShipcraftCli::with_program`, `with_temp_dir` and `with_cancel`; `ShipcraftRed::red` and `red_fix`; `ShipcraftRedo::redo`; `ShipcraftPr::pr`; `ShipcraftCheck::check`; `shipmaster_platform::Cancel`; and `ToolError::Cancelled { what, detail }` with `what` one of `shipcraft red`, `shipcraft red --fix`, `shipcraft red --redo`, `shipcraft pr` and `shipcraft check`, and `detail` `cancelled`.

The program's texts are today's. The interrupted refusal, with `<S>` `SIGINT`, `SIGTERM` or `SIGHUP`:

```
shipmaster refused: shipmaster run was interrupted
Why: shipmaster got <S> while no agent session ran
Next: set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D item/002-rounds-and-sha to start over (this drops any commit on item/002-rounds-and-sha), or finish the item by hand on item/002-rounds-and-sha
```

The refusal of a `shipcraft red` that a signal ended alone:

```
shipmaster refused: shipcraft red failed
Why: ended by a signal; stderr:
Next: set aside the session's files (git stash push --include-untracked), then git switch main && git branch -D item/002-rounds-and-sha to start over (this drops any commit on item/002-rounds-and-sha), or finish the item by hand on item/002-rounds-and-sha
```

Exit codes: 130 (SIGINT), 143 (SIGTERM), 129 (SIGHUP), 1 (the refusal). The journal is `.git/orq/journal.jsonl`; the cases read the `result` of its last row with `kind` `end` and `phase` `red`.

## Acceptance criteria (countable)

Cases 1 to 4 are added to `crates/shipmaster-cli/tests/run_interrupt_group_lock.rs`, with its fixture: item 002 runs through its RED session to a fake `shipcraft red` that writes its pid and runs `exec /bin/sleep 300` (the file's `lock` mode). `shipmaster run` runs in a process group of its own. Each case signals the fake's pid alone, then, 200 ms later, the run's pid. Stdout is the first four lines of item 002's run, through `shipmaster: red ended: exit 0`.

1. `a_group_sigint_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted`: with SIGINT, the RED end row is `interrupted`, the exit code 130, and stderr the interrupted refusal with `SIGINT`. Reproduces E38: fails at RED with the row `refused` (fact 2).
2. `a_group_sigterm_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted`: the same with SIGTERM, exit 143. Fails at RED.
3. `a_group_sighup_that_ends_shipcraft_red_before_the_run_reads_it_ends_the_red_attempt_interrupted`: the same with SIGHUP, exit 129. Fails at RED.
4. `shipcraft_red_ended_by_a_sigint_the_run_never_gets_is_still_refused`: SIGINT to the fake alone, none to the run. The row is `refused`, the exit code 1, stderr the refusal of a `shipcraft red` ended by a signal, and the run exits less than `SIGNAL_GRACE` + 5 s after the signal. Control: passes at RED.

Cases 5 to 9 are in `crates/shipmaster-adapter-shipcraft/tests/shipcraft_signalled.rs` (new). Each runs one call on a thread, against a fake `shipcraft` that runs its preamble, writes its pid and then runs its body, an adapter given `with_temp_dir` and `with_cancel`. It sends the signal to the fake's pid and sets the cancel as the case says.

5. `each_long_class_call_whose_child_a_signal_ended_returns_cancelled_once_the_cancel_comes`: for each of `red`, `red_fix` (with a release tag and a time), `redo`, `pr` and `check`, and each of SIGINT, SIGTERM and SIGHUP, with the body `exec /bin/sleep 30`, the cancel set 200 ms after the signal: the call returns `Cancelled` with its `what` and `cancelled`. Fails at RED, in each row: today it is `Failed`.
6. `a_child_ended_by_a_signal_after_the_cancel_returns_cancelled_at_once`: `red`, the cancel set before SIGINT: `Cancelled`, less than 1 s after the signal. Fails at RED.
7. `a_child_ended_by_a_signal_the_run_never_gets_is_still_a_failure`: `red`, SIGINT, no cancel: `Failed { what: "shipcraft red", detail: "ended by a signal; stderr: " }`, less than `SIGNAL_GRACE` + 3 s after the signal. Control.
8. `a_child_ended_by_sigkill_is_read_at_once`: `red`, SIGKILL, the cancel 200 ms later: the same `Failed`. Control: a GREEN that waits on every signal fails it.
9. `a_child_that_exits_1_after_the_signal_is_read_at_once`: `red`, a fake that sets its trap before it writes its pid (so the signal always finds the trap), a body that loops on short sleeps; on SIGINT the trap prints a three-line `shipcraft refused: x` refusal on stderr and exits 1; the cancel 200 ms later: `Refused` with that refusal. Control: a GREEN that waits on every exit 1 fails it (choice 4).

| Boundary | Cases |
|---|---|
| Each watched signal, through the program | 1, 2, 3 |
| The cancel comes late, already set, never | 1, 5, 6, 4, 7 |
| Each long-class call | 5 |
| Another signal, an exit after the signal | 8, 9 |

### Locked cases the change could affect

None changes. The closest, which pass at the GREEN unchanged:
- `a_group_sigint_during_shipcraft_red_ends_the_red_attempt_interrupted` (item 096, criterion 18, same file): the cancel is set when the child ends, so the wait returns at once; it gave 20 of 20 `interrupted` at the RED and at the GREEN.
- `a_long_class_call_finishes_and_the_next_returns_cancelled` (`shipcraft_cancelled.rs`): its child exits 0 after the cancel, which is read at once.
- `a_stop_during_shipcraft_stops_it_and_parks` (`shipcraft_deadline.rs`): its long-class child exits 0.
- `shipcraft_report.rs`'s delivery case with `kill -KILL $$`: SIGKILL is not waited on, and that adapter has no cancel.
- `crates/shipmaster-core/tests/run_red.rs` ("ended by a signal" of a session): the agent runner is not changed.

## Limits and open points for later items (not tested here)

- L1: a `shipcraft` that catches the signal and exits with a code, for example 1 with a refusal, is read at once. If its end reaches the run before the run's own copy of the signal, the row is still `refused`. The installed `shipcraft` ends by the signal (fact 9, read), so this is a limit for a later `shipcraft` that handles SIGINT.
- L2: the same race can happen in any other child step whose child a group signal ends: git, gh, `shipcraft status` and `report --json`, the agent session. Short-class calls and the agent runner already have the cancel while they run, so their window is the time between the child's end and the runner's next read of the flag. No case covers them, and no failure of theirs was seen.
- L3: the wait reads the run's cancel, not the signal itself. A child that a signal from somewhere else ended while the person also stops the run within 2 s is read as interrupted. That is the right end for the run.
- L4: the gate ran on macOS only. CI's Linux job runs the cases.

## Pre-RED gate

- Anchor: 261abbf
- Result: passed
- Cases: 9
- Product lines: 40
- Adversarial check: 261abbf

The adversarial check, by another session, read 261abbf (main was ae477e6 by then: the docs of items 156 to 158, and item 156's change to the journal adapter and the core's journal; none touches the shipcraft adapter, and the RED and the GREEN applied on ae477e6 passed the nine cases, `shipcraft_cancelled.rs`, `shipcraft_deadline.rs` and the whole of `run_interrupt_group_lock.rs`). It ran the RED (d4c1f78) and the GREEN (8a3b3a9) again; a target folder shared with other worktrees served a stale library once, so each run rebuilt the sources it ran. At the RED, cases 1, 2, 3, 5 and 6 failed, each for the reason its case gives (the row `refused`, or `Failed`), and the controls and item 096's case passed. At the GREEN, the nine cases passed five runs out of five; the whole workspace, 1,913 of 1,913; `cargo fmt --check` and clippy passed. Eight wrong GREENs each failed a locked case: a wait on every signal (case 8); a wait on every failed end (cases 8 and 9); the cancel read once, with no wait (cases 1, 2, 3 and 5); `Cancelled` with no cancel (cases 4 and 7, and 1 to 3); the whole bound slept before the cancel is read (case 6); SIGINT only (cases 2, 3 and 5); `red` only (case 5); a bound of 100 ms (cases 1, 2, 3 and 5). Not pinned by a case, and not needed for the fix: a bound anywhere from about 200 ms to `SIGNAL_GRACE` + 3 s passes; the park under `with_stop` and the rule that an adapter with no cancel never waits have no case; at the RED, case 5 stops at its first row, and the wrong GREENs for SIGINT only and `red` only show that its other rows count. The release tag holds: shipcraft-orchestrator-v0.43.0 is the first tag that holds both c3bd6d2 and 7a0141c. No other item's contract on main and no locked test says otherwise. No test changes. Product lines confirmed: 40 added, 0 removed, 54 measured.

The adversarial check is added by a session other than the author (ADR-013).

## Expected size

9 cases, all new, 4 of them controls (4, 7, 8 and 9). The cap is 24. At RED, 5 fail.

Product lines, measured against main at 261abbf, without tests and docs: 40 added and 0 removed, all in `crates/shipmaster-adapter-shipcraft/src/lib.rs`; 54 at the factor 1.36, far under the limit of 600. The RED's stub is 4 of them. Tests: 209 lines in one new file and 89 added to one older one. Docs: none.

## For the desktop app

> Changed: none. The app's runs get the same `Cancelled` from the shipcraft adapter that a cancelled call already gives them.
