# Item 160: A stopped run stops its gh call before it exits

Lane: behavior
Area: cli, platform, run
Branch: item/160-stopped-run-stops-its-gh
Fixes release: shipcraft-orchestrator-v0.42.0
Escape: E39 (POC-058)

This is a fix of shipped behavior: item 078 (73edd05, #137) made spec-04 say that after the signal a short git, gh or shipcraft call "is stopped otherwise (SIGTERM, then SIGKILL after 3 s)", and its exit path never waited for that stop. The first release that holds 73edd05 is `shipcraft-orchestrator-v0.42.0` (`git tag --contains 73edd05`). So the RED runs `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.42.0`. The repro records only the day the defect was noted (2026-12-16, a reviewer's note in item 137's check), not a time, so there is no `--reported-at` and no `Reported at:` line.

What changes:
- After SIGTERM, SIGINT or SIGHUP, `shipmaster run` waits for every git, gh or shipcraft call that was given the run's cancel to end before it exits. Those are the short calls; the runner already stops each one with the processes it started (SIGTERM, then SIGKILL after 3 s; items 078 and 101). Today `main` writes the interrupted refusal and returns at once, the process ends, and the runner thread that was about to stop the call dies with it: the call keeps running.
- The wait is bounded (6 s), and it never waits for a long-class call (`git commit`, `git switch`, `git worktree add`, `shipcraft red`, `check`, `pr`), which is given no cancel and still runs on after the exit, as today.
- The exit code, the refusal and every printed line stay as they are.

What does not change: the runner's stop itself (items 078 and 101), the order of the cancel branch (item 081: the draft, the session and the notify program are stopped, the open attempt is ended), the refusal texts, and `shipmaster queue`'s own signal handling.

Order and release: any time. It needs no other item, and no mechanical pre-item.

Status: draft by Claude, 2026-12-22. The pre-RED gate ran the same day in a scratch clone of main at d12ea58, then again on 261abbf: the RED commit, then the GREEN commit, with every case below (Measured for this item, facts 6 to 8). Both open decisions are decided (Choices).

## Discovery card

- Problem:
  - A person stops `shipmaster run` with Ctrl-C or SIGTERM while it reads the PR with `gh` (after `shipcraft pr`, in the merge wait, or while it asks for item 137's rerun). `shipmaster run` exits at once with its interrupted refusal, and the `gh` it started keeps running in the background, with no parent that will stop it. spec-04 says that call is stopped before the exit.
- Success signal:
  - After the signal, no `gh` (and no short `git` or `shipcraft` call) that `shipmaster run` started is still running once it has exited, at each of the four `gh` call sites, for SIGTERM and SIGINT.
  - A `gh` that ignores SIGTERM is killed after 3 s, and `shipmaster run` exits right after.
  - A `shipcraft pr` that is running when the signal comes still runs on after the exit, and the exit is not delayed.
- Out of this item:
  - `shipmaster queue`'s own `gh` reads after its signal (it uses `with_stop`, and its exit is `signal_hook`'s conditional shutdown; not measured here; L2);
  - a process that a stopped call left out of reach (in another session, re-parented before the stop read the process table): items 101's limits, unchanged;
  - the long-class calls, which still run on after the exit (spec-04).
- Process:
  - RED: one new test file, `crates/shipmaster-cli/tests/run_interrupt_gh.rs`. It needs no stub and changes no product file. It runs `cargo fmt` and clippy first, then `shipcraft red --fix --fixes-release shipcraft-orchestrator-v0.42.0`.
  - GREEN: one commit: the runner's count and its wait in `shipmaster-platform`, the wait in `shipmaster-cli`'s `run_end`, and one sentence each in spec-04 and spec-06. It stops above 600 added product lines (measured times 1.36).
  - After the merge, the session that runs the item closes the escape with `shipcraft escape close 39 --suite crates/shipmaster-cli/tests/run_interrupt_gh.rs --test sigterm_stops_the_gh_pr_read_after_shipcraft_pr`, the first case.

## Choices

- choice 1: the leak is in the shared exit path, not in the GitHub adapter. `GhCli::run` gives its cancel to the runner, and the runner does stop `gh` once it sees the cancel (it reads the cancel every 10 ms, then reads the process table and sends SIGTERM through `/bin/kill`). But `run_end` returns as soon as the cancel branch has stopped the sessions and ended the open attempt, and the process ends before the runner thread has sent its first signal (fact 3). So the fix is one wait in `run_end`, and it covers every short git, gh and shipcraft call, not only `gh`. Case 7 shows it for `shipcraft status`.
- choice 2: the wait covers the calls given a cancel, not the run thread. Item 096's `Interrupted::returned_within` waits for the whole run to return, and the run does not return while a long-class call runs, since that call has no cancel and runs to its end or its deadline. `run_interrupt_gate.rs` (item 055, locked) needs the exit within 3 s of SIGTERM while `shipcraft red` is held, and case 8 needs it while `shipcraft pr` is held, so a wait on the run thread with any bound above 3 s breaks them, and one at or below 3 s cannot cover case 6. The runner counts the calls of the process that were given a cancel, from before their cancel check to their return, and `run_end` waits until that count is 0 (open decision (a)).
- choice 3: the count is process-wide (a `static AtomicUsize` in `runner.rs`). `shipmaster run` has one run, and so one cancel, per process. It is incremented before the call's first cancel check, so once the cancel is set, a waiter that read 0 cannot miss a call that starts later: that call reads the cancel after its increment and starts nothing. A caller that lives on with several runs (the desktop app of ADR-012) would wait for the other runs' calls too; nothing but `shipmaster-cli` calls the wait (open decision (b)).
- choice 4: the bound is 6 s, `runner::STOP_BOUND`: the stop's SIGTERM grace (3 s) and its pipe grace (2 s), and 1 s for the process table and the signals. A wait that passes the bound is not reported; the exit goes on as today.
- choice 5: this partly reverses item 096's choice 5 ("`orq-cli` does not wait"). The CLI still does not wait for the run to return; it waits only for the short calls being stopped. Item 096's `returned_within` is unchanged.
- choice 6: spec-04's exit codes bullet keeps its 3 s bound for a call that ends on SIGTERM, and says that a call that does not is killed at 3 s and the exit follows (case 6 exits in about 3.1 s). spec-06 point 4, which spec-04 cites for that bound, says the same. One sentence in each, in the GREEN commit.
- choice 7: the item 137 rerun site (`gh run rerun <run> --failed`) is a write, but spec-04 lets only `git commit`, `git switch`, `git worktree add`, `shipcraft red`, `check` and `pr` finish; every gh call is stopped. Case 9 runs it.
- choice 8: the release is the first tag that holds 73edd05, as in items 136 and 140. Before item 078, a call already running finished, and spec-04 said so.

Decisions (each was open for the owner; this file does the recommended answer):
- (a) choice 2: a count of the cancellable calls in the runner, against a wait on the run thread (`returned_within`), which breaks the locked `run_interrupt_gate.rs` (`red` and `worktree` modes, both stderr variants) and case 8. Decided 2026-12-22 by the owner's standing rule: the recommended answer, the count.
- (b) choice 3: a process-wide count, against a count per cancel, which would change item 078's frozen `Limits::cancel` (`Option<&AtomicBool>`) to a `Cancel`, in every adapter. Decided 2026-12-22 by the owner's standing rule: the recommended answer, the process-wide count.

Sources: items 055, 078, 081, 096, 101 and 137; `docs/specs/spec-04-cli.md` (exit codes) and `spec-06-environment-contract.md` (section 4); `docs/escapes/repro/poc058-E39.md`.

## Measured for this item

Read and run at d12ea58, on macOS, in a scratch clone with its own target folder; real git; fakes of `gh`, `shipcraft`, `codex` and `claude` first on the PATH.

1. The call sites. `GhCli::run` (`crates/shipmaster-adapter-github/src/lib.rs`) passes `Limits { deadline, cancel: self.stop.as_ref().map(Cancel::flag) }`, and `run_item` (`crates/shipmaster-app/src/run.rs`) builds its `GhCli` `with_cancel(cancel)`. Every gh call goes through it: `gh pr view`, `gh api`, `gh run view` and `gh run rerun`. Long-class git and shipcraft calls pass `cancel: None`; short ones pass the cancel.
2. The runner (`crates/shipmaster-platform/src/runner.rs`) reads the cancel every 10 ms; on a cancel, `stop` reads the process table, sends SIGTERM to the child and its descendants through `/bin/kill`, waits up to 3 s, then SIGKILL, then up to 2 s for the pipes.
3. The exit. `run_end` (`crates/shipmaster-cli/src/main.rs`) on `RunEnd::Interrupted` reads the first signal, builds the refusal, writes it and returns 128 + the signal: it never waits for the run thread or the runner. The same holds since item 078: at 73edd05 the watcher thread called `std::process::exit` after the refusal.
4. Reproduction: `run_interrupt_gh.rs` at the RED commit, run five times in a row (`cargo test -p shipmaster-cli --test run_interrupt_gh`): cases 1 to 7 and 9 failed in every run (8 of 9), each with "the process shipmaster run started is still running after it exited", with the right exit code (143 or 130); the control, case 8, passed in every run. No fake was left running after the runs (`ps`).
5. The fix confirmed the leak point: with only the wait of choice 2 added, the nine cases passed, five runs out of five.
6. The gate's commits (local, in the scratch clone, never pushed): the RED, 23abffc ("test: RED for item 160, ..."), only the new test file; the GREEN on top of it, 2b83a26 ("feat: item 160, ..."), with `runner.rs`, `main.rs` and spec-04.
7. At the GREEN: `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed; the whole workspace, `cargo test --workspace --locked --no-fail-fast` with `SHIPMASTER_SESSION` and `ORQ_SESSION` unset: 1,904 cases passed and 0 failed, in 449 `test result` lines (an earlier run in the same target folder hit failures that came from the shared build folder being rebuilt under it, not from this change; the clean rerun is the one counted).
8. Re-gate on 261abbf (main after item 106 and the hook change of #244), on a new branch (local, never pushed): the RED commit, 86c94cd, applied cleanly; the GREEN, 70e4a35, conflicted only in spec-04's text, where main had added item 106's `shipmaster item ready` lines; the resolution keeps main's text and makes this item's one-sentence edit. At the RED, the nine cases failed 8 of 9 (the control passed), each with the leak message, and case 1 failed five runs out of five. At the GREEN: the nine cases passed, case 1 five runs out of five; `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed; the whole workspace, `cargo nextest run --workspace` with `SHIPMASTER_SESSION` and `ORQ_SESSION` unset: 1,913 of 1,913 passed. No fake was left running (`ps`). The product diff is the same as at d12ea58.

## Behavior

`shipmaster run`, interrupted by SIGINT, SIGTERM or SIGHUP:

1. As today: no new git, gh or shipcraft process starts; the cancel branch stops the draft and the agent session, stops the notify program and ends the open attempt.
2. New: it waits until every git, gh or shipcraft call that was given the run's cancel has returned, at most 6 s. Each such call is being stopped by the runner as items 078 and 101 say: SIGTERM to it and to its descendants, then SIGKILL after 3 s.
3. As today: the worktree-kept line on stdout when there is one, the interrupted refusal on stderr, exit 128 + the signal's number.

A long-class call (`git commit`, `git switch`, `git worktree add`, `shipcraft red`, `check`, `pr`) is not waited for, and still runs on after the exit. No text and no exit code changes.

### Docs (the GREEN's edit)

`docs/specs/spec-04-cli.md`, the exit codes bullet: "(SIGTERM, then SIGKILL after 3 s; items 078 and 101). It then exits within 3 s with no session running" becomes "(SIGTERM, then SIGKILL after 3 s; items 078 and 101), and shipmaster run waits for that stop before it exits (item 160). It then exits within 3 s with no session running, or once that SIGKILL came,".

`docs/specs/spec-06-environment-contract.md`, point 4, the bounds bullet: "and within 3 s when no session runs. These are the bounds of today's constants (two sessions stopped one after the other, plus three 1 s writes), not a new watchdog." becomes "and within 3 s when no session runs, or right after the SIGKILL at 3 s of a short git, gh or shipcraft call that ignored SIGTERM (item 160). These are the bounds of today's constants (two sessions stopped one after the other, plus three 1 s writes, and the runner's 3 s SIGTERM grace), not a new watchdog." Without it, case 6's exit at about 3.1 s breaks spec-06's 3 s rule. The gate's GREEN commit (70e4a35) holds only the spec-04 edit; the GREEN adds this one too.

## Frozen interface

The tests call the program only: `shipmaster run <project> <item>` in a process group of its own, a signal to its pid alone (`kill -s TERM <pid>` or `kill -s INT <pid>`), its exit code (143 for SIGTERM, 130 for SIGINT), and `kill -0 <pid>` of the held fake 500 ms after the exit. No product name, argument, result, text or exit code that a test checks changes.

The GREEN adds, and no test calls (the GREEN may name them otherwise):

```rust
// shipmaster-platform, runner.rs
pub const STOP_BOUND: Duration; // 6 s
/// True once no call given a cancel is running in this process, read every 10 ms, at most `bound`.
pub fn cancelled_calls_ended_within(bound: Duration) -> bool;
```

Unchanged: item 078's `runner::run`, `Limits` and `Ended`; item 081's `Cancel` and `until_cancelled`; item 096's `RunEnd`, `Interrupted` and `returned_within`; every adapter's `with_stop` and `with_cancel`.

## Acceptance criteria (countable)

All in `crates/shipmaster-cli/tests/run_interrupt_gh.rs` (new, `#![cfg(unix)]`, with `fixtures/run_support.rs`). The fixture is `run_pr.rs`'s item 002 run (fakes of `shipcraft`, `codex`, `claude` and `gh`, a real git), copied, since `run_pr.rs` is locked: the RED and GREEN sessions commit, `shipcraft pr` prints the approving report, `gh pr view` gives PR #13 open at the head, `gh api` the green status. The held call writes its pid to `held.ready` and then `exec /bin/sleep 300`, so the pid it wrote is the process that must be gone. `shipmaster run` runs in a process group of its own, which a guard kills when the case ends; the signal goes to its pid alone. A case passes when the exit code is 128 + the signal's number, the held process is not alive 500 ms after the exit (`kill -0` fails), and the exit came within the bound given, counted from the signal.

1. `sigterm_stops_the_gh_pr_read_after_shipcraft_pr`: the first `gh pr view` (after `shipcraft pr`) held; SIGTERM; exit 143 within 3 s. The escape's reproduction. Fails at RED: the gh is still running.
2. `sigint_stops_the_gh_pr_read_after_shipcraft_pr`: as 1, with SIGINT; exit 130. Fails at RED.
3. `sigterm_stops_the_gh_commit_status_read`: the `gh api .../commits/<head>/status` read held; SIGTERM; exit 143 within 3 s. Fails at RED.
4. `sigterm_stops_the_merge_wait_gh_read`: the second `gh pr view` (the merge wait's read) held; SIGTERM; exit 143 within 3 s. Fails at RED.
5. `sigint_stops_the_merge_wait_gh_read`: as 4, with SIGINT; exit 130. Fails at RED.
6. `a_gh_that_ignores_sigterm_is_killed_before_the_exit`: as 1, the held gh first runs `trap '' TERM`; exit 143 within 6 s. Fails at RED.
7. `sigterm_stops_a_held_shipcraft_status`: the first `shipcraft status` (a short call) held; SIGTERM; exit 143 within 3 s. Fails at RED.
8. `sigterm_leaves_shipcraft_pr_running_and_exits_at_once`: `shipcraft pr` (long-class) held; SIGTERM; exit 143 within 3 s, and the held `shipcraft pr` is still alive 500 ms after the exit. Control: passes at RED.
9. `sigterm_stops_the_gh_run_rerun_of_a_lost_job`: item 901 (mechanical) with `ci = "github"` and `suite_checks = ["suite"]`, from `run_rerun.rs`'s lost-runner case (copied, that file is locked): the first `shipcraft pr` refuses on a failed suite whose only failed job got no runner, so the run asks for `gh run rerun 4242 --failed`, which is held; SIGTERM; exit 143 within 3 s. Fails at RED.

| Boundary | Cases |
|---|---|
| Each gh call site: PR read after `shipcraft pr`, status read, merge wait, item 137's rerun | 1, 3, 4, 9 |
| SIGTERM and SIGINT | 1, 2, 4, 5 |
| A call that ends on SIGTERM, and one that ignores it | 1, 6 |
| Short and long-class calls | 7, 8 |

### Locked cases the change could affect

None changes: the whole workspace passed at the gate's GREEN with no existing test file touched. The closest: `shipmaster-cli`'s `run_interrupt.rs`, `run_interrupt_gate.rs` (exit within 3 s while `shipcraft red` is held), `run_interrupt_blocked.rs`, `run_interrupt_group_lock.rs`, `run_interrupt_startup.rs`, `run_draft_interrupt.rs`, `run_pr.rs` (AC 21, the merge wait and `shipcraft pr` signals), `queue_signals.rs`; `shipmaster-app`'s `run_cancel.rs`; `shipmaster-platform`'s runner cases; the GitHub adapter's `gh_stop.rs` and `gh_cancel.rs`; and `shipmaster-arch`.

## Limits and open points for later items (not tested here)

- L1: the wait is bounded at 6 s. A call whose stop takes longer (a pipe held by a process out of reach, item 101's L-points) is left as today, and the exit goes on.
- L2: `shipmaster queue` is not changed. Its own `gh` reads use `with_stop`, and a signal ends it through `signal_hook`'s conditional shutdown, so a `gh` it is running may be left the same way. Not measured; a later item can reproduce it with the same fakes.
- L3: the count is process-wide (choice 3). A process with several runs that calls the wait would wait for all their cancellable calls.
- L4: a long-class call still runs on after the exit (spec-04), so a person who stops the run during `shipcraft pr` must still check it, as the interrupted refusal says.

## Pre-RED gate

- Anchor: 261abbf
- Result: passed
- Cases: 9
- Product lines: 49
- Adversarial check: 261abbf

The adversarial check, by another session, read 261abbf (main was 69fbfc7 by then, which adds only the docs of items 156 to 158; none of them touches `run_end`, spec-04's exit codes bullet or the gh call sites) and ran the RED (86c94cd) and the GREEN (70e4a35) again, in its own target folder (a target folder shared with other worktrees served a stale binary). At the RED, case 1 alone failed 10 runs out of 10, with the leak message, and case 6 10 out of 10. Run as a whole file on a loaded machine, the RED cases are a race: the runner thread sometimes sends SIGTERM before the process ends, so case 1 passed 2 runs out of 12 and one run passed 3 of the 8 failing cases. Case 6 never passed at the RED: a gh that ignores SIGTERM can only die by the SIGKILL at 3 s, which a process that exits at once never sends; it is the sure reproduction, and `shipcraft red` on a busy machine may see one of the others pass. At the GREEN, the file passed 15 runs out of 15, 9 of them as three copies at once; `cargo fmt --check` and clippy passed; the whole workspace, 1,913 of 1,913; `run_interrupt_gate.rs` and `run_interrupt.rs` passed three runs out of three. Three wrong GREENs each failed one locked case: a count of `gh` calls only (case 7), a bound of 2 s (case 6), and a count of every call, long-class ones included (case 8, the exit waits 6 s for `shipcraft pr`). One rule was wrong and is fixed in this file: spec-06 point 4 still said 3 s with no session running, against case 6; the GREEN now edits it too (Docs). No test changes. Product lines confirmed: 49 added, 2 removed.

Another session fills the adversarial check line, as ADR-013 says; the session that wrote this file does not.

On 261abbf, the RED commit failed 8 of 9 cases, each for the reason its case gives, case 1 five runs out of five, and the control passed; the GREEN passed all nine, case 1 five runs out of five, and the whole workspace, 1,913 of 1,913 (fact 8). The first gate, on d12ea58, had the same result (facts 4 to 7).

## Expected size

9 new cases, 1 of them a control (8); none changed in place. The cap is 24.

Product lines of the gate's GREEN, without tests and docs: 49 added and 2 removed, in `crates/shipmaster-platform/src/runner.rs` (45 added, 1 removed) and `crates/shipmaster-cli/src/main.rs` (4 added, 1 removed); at 1.36x, 49 is about 67. The limit is 600. Tests: one new file of about 450 lines. Docs: one sentence of spec-04 and one of spec-06.
