# Item 162: Tests cap how long Shipmaster sleeps between reads

Lane: behavior
Area: app, journal, platform
Branch: item/162-tests-cap-the-poll-sleeps

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- With `SHIPMASTER_POLL_MS=<n>` in its environment, `n` a whole number from 250 written in digits only, no sleep of a Shipmaster process that goes through its two real clocks lasts more than `n` milliseconds. That covers the merge wait, the wait for a CI rerun and the second look at a run with no conclusion (30 s today), `shipmaster wait` (5 s) and the wait for a free slot (5 s).
- Unset, or with any other value, every sleep keeps its length, as today, and nothing is printed.
- It only shortens. A sleep already under the cap keeps its length, so the queue's 250 ms step, its 30 s plan tick (120 of those steps) and the 50 ms lock polls never change.
- It is a variable for tests. spec-04 says so, and says that a real run must not set it: at 250 ms the merge wait would call `gh` up to 4 times a second.

What does not change: `shipmaster watch --follow`, which sleeps 500 ms without a clock; the graces after a signal (3 s and 2 s); every limit read from a clock (`--merge-wait`, the deadlines of sessions and commands); `shipmaster start`'s 15 s wait for the lock; and the printed texts. So with the variable set some lines name a time that is no longer true: the slot line (`every 5 s`), `reading again in 30 s`, `reading it again in 30 s` and `120 times, 30 s apart`.

What runs out sooner with the variable set: every limit that counts reads (choice 6).

Order: the item needs no other. The change that makes the suite faster is a mechanical one after it (Follow-up), and only that one touches what POC-058 measures.

Status: draft by Claude, 2026-12-23. The pre-RED gate ran the same day in a scratch worktree of main at 4e80318 (Measured for this item).

## Discovery card

- Problem:
  - Some tests of the real binary wait for Shipmaster's fixed sleeps. `a_change_from_answer_to_a_new_wait` takes 62 s because it sleeps through two 30 s polls. On GitHub these tests hold about 170 s of the 953 s that the suite's tests add up to, on every PR.
- Success signal:
  - With the variable set for the whole suite, every test still passes, and the tests that waited for a poll take seconds (fact 3).
  - With it unset, nothing changes.
- Out of this item:
  - setting the variable in the test fixtures (Follow-up);
  - tests that are slow for another reason: the graces and deadlines they check, loops of 12 rounds, and the cost of starting new scripts on macOS (L1, L2).
- Process:
  - RED: two new test files, `crates/shipmaster-app/tests/poll_cap.rs` and `crates/shipmaster-cli/tests/poll_cap.rs`. No stub and no product file. It runs `cargo fmt` and clippy, then `shipcraft red`.
  - GREEN: one commit: the cap, its use in the two clocks, and one bullet in spec-04. It stops above 100 added product lines.

## Choices

- choice 1: the cap sits in the two real clocks, `SystemClock` (journal adapter) and `RunClock` (app). Every poll of the core sleeps through its `Clock` port, so one rule covers them all and the core does not change. Fake clocks see the same calls as today.
- choice 2: an environment variable, not a flag. The children of `queue` and of `start` inherit it, so a test that starts a queue covers its runs too, and no usage line changes. The evidence is the suite run with the cap (`a_queue_child_is_followed_to_done`, fact 3); no case of this item checks it.
- choice 3: the least value is 250 ms, the queue's own step. Lower would change `QUEUE_POLL`, and with it the 30 s plan tick that spec-05 promises, and the 50 ms lock polls, whose bounds count tries.
- choice 4: a value that is not a whole number from 250 is ignored, without a line. The only effect of a typo is a slow test. A refusal would need a code and a place in every command for a variable no person should set.
- choice 5: digits only. Rust's `parse` also takes `+250`; the first prototype did, and case 3 caught it.
- choice 6: limits that count turns or reads run out after the same number of them, so sooner. With `250`:
  - `shipmaster wait` counts at least 5 s for each turn, whatever the sleep (`TURN_MIN`, item 144). So `--timeout` ends early, and the 120 s it gives a queue to start an item end after about 6 s: it can exit 12 and say `120 s` for an item that the queue would still start at its next 30 s plan;
  - its 12 failed reads in a row take about 3 s, not 55 s, and the two reads that must agree are 250 ms apart, not 5 s;
  - in a run, the 120 reads of a CI rerun take about 30 s, not 60 min; the 3 reads of a run with no conclusion half a second, not 1 min; and the 5 failed reads in a row 1 s, not 2 min.
  That is accepted for a variable of tests, and spec-04 says it. A test of one of these limits through the real binary leaves the variable out.
- choice 7: the item id is 162, the next free number in `docs/items`.

Decisions (each does the recommended answer, open to the owner):
- (a) choice 4: ignore a bad value, against refusing it.
- (b) choice 3: a floor of 250 ms, against any value.

## Frozen interface

- The environment variable `SHIPMASTER_POLL_MS`, read by the process. Valid: ASCII digits only, a value from 250 that fits in 64 bits. Anything else, an empty value included, is as if it were unset.
- `shipmaster_adapter_journal::SystemClock` and `shipmaster_app::run::RunClock::new(Cancel)`, unchanged, both `shipmaster_core::Clock`: `sleep(d)` sleeps for the shorter of `d` and the cap. `RunClock` still returns at the cancel.
- The app test takes `Cancel` from `shipmaster_platform` and `Clock` from `shipmaster_core`. No stub is needed.
- The process may read the variable once. Where the code that reads it lives is free.

## Acceptance criteria

1. With `SHIPMASTER_POLL_MS=250`, a 5 s sleep of either real clock ends after about 250 ms, and with `400` after about 400 ms.
2. A sleep shorter than the cap keeps its length.
3. Unset, or with a value that is not a whole number from 250 in digits only, a sleep keeps its length.
4. For an item in `later` that nothing runs, `shipmaster wait` with the variable reads again after the cap and prints the same bytes, with the same exit code, as without it.
5. With the variable set, a sleep of `RunClock` still ends at the cancel.
6. A value that is ignored prints nothing.

## Test cases

In `crates/shipmaster-app/tests/poll_cap.rs` (new). Each sleep runs in a process of its own: the test binary starts itself with `--exact child_sleeps_once`, a helper that returns at once without its own variables, so no test changes the runner's environment.

1. `a_long_sleep_ends_at_the_cap`: both clocks, `250` and `400`, asked for 5 s: from the cap to under 2 s. Fails at RED: 5 s.
2. `a_sleep_under_the_cap_keeps_its_length`: both clocks, `60000`, asked for 600 ms: from 600 ms to under 20 s. Passes at RED (a control).
3. `unset_or_not_a_number_from_250_changes_nothing`: both clocks, asked for 600 ms: unset, empty, `0`, `249`, `-250`, `+250`, `250.5`, ` 250`, `250ms` and a number over 64 bits: at least 600 ms, and nothing on stderr. The children run at the same time. Passes at RED (a control).
4. `a_capped_run_clock_still_wakes_on_the_cancel`: `10000`, so the cap shortens the sleep, `RunClock` asked for 30 s, another thread cancels after 100 ms: from 100 ms to under 5 s. Passes at RED (a control).

In `crates/shipmaster-cli/tests/poll_cap.rs` (new):

5. `wait_reads_again_after_the_cap_and_prints_the_same`: `shipmaster wait q.toml p1 901` on an item in `later` that nothing runs, which ends on its second read. After one call that is not timed (the first start of a new binary can take seconds on macOS), the call without the variable takes at least 5 s, the call with `250` under 5 s, and both give the same exit code, stdout and stderr. Fails at RED: both take 5.2 s.

### Locked cases

None changes. The whole workspace ran with the variable unset and with it set to `250` for every test (facts 2 and 3).

| Boundary | Cases |
|---|---|
| Over and under the cap | 1, 2 |
| The least value, and what is not a number | 1, 3 |
| Both real clocks | 1, 2, 3 |
| The cancel under a cap | 4 |
| An ignored value is silent | 3 |
| A real command, and its output | 5 |

## Measured for this item

On macOS, 16 cores, 4 test threads, main at 4e80318. The prototype: one function in `shipmaster-platform`, called by both clocks.

1. At RED (the product files of main), cases 1 and 5 failed and cases 2, 3 and 4 passed, 3 of 3 runs. With the prototype all 5 passed, 7 of 7 runs. Another session checked the first draft and its 4 cases with nine wrong versions of the code; two passed them all: a cap that ignores the cancel, and a line printed for a bad value. Case 4 and the stderr check of case 3 were added for them, and each now fails its wrong version. On that first draft, in 5 runs made on battery while the machine went to sleep and beside another build, some had one failed test, whose name was not kept; the time bound of case 5 was widened after that. The review of PR 260 then asked for the `400` of case 1 and for a cap under the asked sleep in case 4 (it was `60000`); neither was run with the prototype.
2. The workspace with the variable unset: 1,954 of 1,955 in 424 s of tests, and later, with the new files, 1,959 of 1,960 in 465 s. The two failures are not this item's. `wait_prints_its_commands_without_the_file` compared two outputs and only one had item 144's line `this machine probably slept`. `timeout_kills_the_group_and_cleans_codex_output_directory` passed 3 of 3 alone afterwards.
3. The workspace with `SHIPMASTER_POLL_MS=250` for every test: 1,955 of 1,955 in 366 s, and later, with the new files, 1,960 of 1,960 in 297 s (before case 4 was added). The load of the machine was not the same in the four runs, so they say that the suite gets faster locally, not by how much. One more run is void: it shared the machine with another build and a sleep, had 12 failures in about 1,050 tests, every one a time limit or a fake program that started too late, and was stopped. The tests below are from the first run of each kind.

| Test | Unset | 250 | On GitHub today |
|---|---|---|---|
| `change_request a_change_from_answer_to_a_new_wait` | 62.7 s | 3.5 s | 61.8 s |
| `wait a_queue_child_is_followed_to_done` | 36.3 s | 4.6 s | 35.8 s |
| `wait a_plain_run_is_followed_to_its_end` | 36.6 s | 4.7 s | 30.8 s |
| `installation_queue wait_prints_its_commands_without_the_file` | 31.8 s | 3.2 s | 31.3 s |
| `wait a_killed_run_ends_the_wait` | 26.1 s | 11.3 s | 22.7 s |
| `wait it_writes_nothing_and_calls_no_one` | 11.8 s | 1.9 s | 10.7 s |

4. On GitHub (run 51285092221) the 1,955 tests add up to 953 s over 4 threads and take 240 s. Taking the local times with the cap for the tests that waited, about 170 s of the sum goes away, so about 40 s of the 240 s. This is an estimate: no GitHub run used the cap.
5. Product lines: 19 added and 2 removed. Tests: 160 lines.

## Follow-up (mechanical, not in this item)

One change with no product line sets `SHIPMASTER_POLL_MS=250` in the fixtures that start the binary, as PR 233 did for `SHIPMASTER_HOME` (`run_support.rs`, `write_set.rs` and the tests that build their own command). A test that checks a real interval removes it.

That change shortens `shipcraft red` and the suite on the PR, which POC-058 reads. It waits until the window of phase 3 closes (2027-01-05 at the latest: two weeks from its restart on 2026-12-22) or is noted in the POC with its merge time. This item's own merge changes no test time that matters, so it can land at any time.

## Limits and open points for later items (not tested here)

- L1: with the cap, 53 tests still took more than 5 s locally. The largest check a real grace or deadline, or repeat a case 12 times (`stop_session_waits_for_group_after_kill`, 39 s).
- L2: on this Mac the first start of a new script takes about 147 ms, and the second 4 ms (medians of 60), while `syspolicyd` uses a whole core during the suite. Tests write new fake programs all the time, so this may cost more locally than the polls. It is a setting of the machine, not of this repository.
- L3: agent sessions keep every `SHIPMASTER_` variable but `SHIPMASTER_HOME` (item 161), so a session started by a run with the cap has it too, and so do the `shipcraft` commands of that run.
- L4: the cap in a real run would read GitHub up to 4 times a second (choice 3). Nothing refuses it.
- L5: the gate ran on macOS only. No case depends on the OS except case 5, which is `cfg(unix)`.

## Pre-RED gate

- Anchor: 4e80318
- Result: passed
- Cases: 5
- Product lines: 19
- Adversarial check: 4e80318

## Expected size

5 new cases, 3 of them controls, and the helper `child_sleeps_once`, which the suite counts as a test. Product lines: 19 added and 2 removed, 26 at the factor 1.36. The GREEN stops above 100. No split.
