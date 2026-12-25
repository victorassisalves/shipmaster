# Item 163: One queue per project

Lane: behavior
Area: app, cli, core, journal, queue, refusal, run, status
Branch: item/163-one-queue-per-project

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- Every `shipmaster queue` holds the project's queue lock, `<G>/orq/queue-project.lock` in the project's git common dir `<G>`, for each project its file names, while it plans it (ADR-018 decision 6). It takes them before its first plan, tries again at each plan each project it does not hold, and lets go of a project its file no longer names. The lock's text names the queue file's canonical path, the project's name in that file, the pid and the time.
- A project whose lock a queue of another file holds starts nothing in this queue. Neither does one whose lock is free but names another file whose item locks of the project are still held (that file's queue stopped and left its children running). Its Now entries wait with `another shipmaster queue runs this project: <file> (pid <pid>)`, which `queue` prints as a wait line and `status` shows. Nothing else in the file waits.
- `shipmaster run --queue=<file>`, typed or given by a queue, probes the lock and refuses with a new code, `project_in_other_queue`, when it is held and its text names another file.
- `shipmaster queue` and `start` still refuse inside an agent session before they read anything, so a session takes no project lock.
- No key, document version, usage line or golden file changes. The status document gains one `reason` value, `other_queue`.

Order: ADR-018's item F (decision 11, row 6). It comes after item A2 (item 161), on main since 79a71f4. Items C (`queue import`) and B (`project add`, which refuses through this lock) come after it.

Status: draft by Claude, 2026-12-23. The pre-RED gate ran the same day in a scratch clone of main at 79a71f4, on a branch of its own: this item's RED commit, ec3db4b, then its GREEN commit, 4194fbd, with every case as below. A review of the first gate (RED 60f2f14, GREEN 039d915) found two places where the GREEN did not do what choice 9 says: a refused run made the run's queue folder, and a run refused on a holder whose text is not a line shipmaster wrote. The probe moved before the folder is made, the run now refuses only on a text that names another file, and rows were added to case 5; the review also added rows to cases 8 and 15 and case 18. The two commits were made again from 79a71f4 (RED 5fe86c6, GREEN 00f1511). The adversarial check of that gate found five changes to `decide` that no case caught: the check of choice 6 skipped for a kept checkout, or placed before steps 4 or 8, after step 10, or after the card and stale-base steps. Case 13 gained rows for each, and the two commits were made again from 79a71f4 with only that test file changed (RED f715d23, GREEN 6b4ef5e). The second adversarial check found three rules this file states that no case caught: a lock `status` cannot read was ignored (choice 7), control characters were kept in the reason and the refusal (the frozen interface), and a take counted a lock held under the same file by another pid as its own (choice 5). Cases 4, 13, 14 and 15 gained a row each, appended after each case's existing checks, and the two commits were made again from 79a71f4 with only those three test files changed. Facts 1, 5 and 6, the whole-workspace run of fact 2 and the first sixteen changes of fact 4 are the third gate's; they carry over, since the RED and GREEN commits differ from that gate's only by those rows. The rest is this run's. On 2026-12-24 a third adversarial check's three rows were added (cases 5 and 16), the item got the id 163, and both commits were made again from main at 407ec9e, with no change of product code: RED 3b9f0fb, GREEN 1f56f7d. A fourth check, by another session, tried 13 more wrong versions of the code: 2 failed older locked cases and 11 passed every case. It found no wrong code, and wrote rows for cases 2, 5, 7, 10, 11, 15, 16 and 17; each of the 11 then failed exactly one case, at its new row. The commits with those rows are RED 0448352 and GREEN d71b151, with the same product code. No fifth check was run. Facts 2 and 3 have the runs. "Run" below means these gates, on macOS only, with real git and fakes of `gh`, `shipcraft`, `codex` and `claude` that record any call. "Read" means read in the code, not run. Every test and every probe ran with `SHIPMASTER_HOME` set to a scratch folder, and with `XDG_DATA_HOME`, `SHIPMASTER_SESSION` and `ORQ_SESSION` unset. The first run of the GREEN without the new tests found the two locked places this item changes in place (fact 1); ADR-018 named one of them.

- choice 1: ADR-018's open question (h) was answered by the owner on 2026-12-21, as recommended: a lock per project in its git common dir. This item opens three small questions, decided below by the owner's standing rule. Where the ADR leaves a detail open, the orchestrating session decided it below, under the owner's standing delegation for the orq items; a later item can change each one.
- choice 2: the lock is `<G>/orq/queue-project.lock`, where `<G>` is what `git rev-parse --path-format=absolute --git-common-dir` prints in the project's path, as the journal's. The folder `orq` is made with mode 0700 when it is missing and the file with mode 0600; a link in place of the file is refused, as for `queue.lock` (item 030). Only `shipmaster queue` writes it. `status`, its readers and `run` only probe it, with one try of a shared lock let go at once, and create nothing. A project with no git common dir has no lock and takes none; it cannot be read, as today.
- choice 3: the text is one JSON line, `{"v":1,"file":"<canonical path>","project":"<name>","pid":<pid>,"since":"<time>"}`, in any key order. `file` is the queue file's canonical path, the one the queue reader gives (`QueueSpec::file()`), so a relative and an absolute spelling of one file name the same file. `project` is the project's name in that file; ADR-018 names the file, the pid and the time only (open decision (a)). The text is kept after the lock is let go, as `queue.lock`'s is; the next take rewrites it whole.
- choice 4: the takes. Each plan of the loop first lets go of each project its file no longer names, or names with another `path` than the one it was taken for, then tries the lock of each project its file names and the queue does not hold: the projects of the first plan, a project added since, and one that another queue held at the last plan (open decision (b)). A queue whose startable entries all wait for another queue ends as it does today when nothing it started runs and no item lock of its own file is held: its `done` line, or `done (--once)` (open decision (c)).
- choice 5: a take. It tries the lock. A holder that only reads (a `status` probe) is tried again, 20 times 50 ms apart. A holder that keeps it is another queue: its file and pid, or, when its text is not a line shipmaster wrote, the lock's own path and no pid. Once taken, when the kept text names another file, or this file under another project name (the project was renamed in it), the take lists the named file's held item locks, `<file>.orq/items/<project>-<id>.lock`, with item 030's listing, and keeps those whose project is exactly the text's `project` (so `p1-2-901.lock` is not an item of `p1`). If one is held, it lets the lock go without writing and gives that file and the kept pid. A listing that fails is an error. Else it writes its text and keeps the lock until the project leaves the file or the queue ends. So after a rename the project's Now entries wait, naming this file, until the children of its old name end; the text keeps the old name until then, and other files keep waiting too. A second name of the same file for the same repository finds the lock held by this process under this file, and counts as held.
- choice 6: the plan. A Now entry of a project another queue runs waits with `OtherQueue` right after the rule of item 135 (not in Now) and before `started already`, the discovery card, the stale base, the areas and the limits. So a fresh entry and a resumed one wait alike; an entry that runs, is done or waits for a person keeps its state; an entry in Next or Later keeps `not in Now`; the entries of the other projects are planned as today. The loop applies its own takes to the facts it gathers, so it never starts in a project whose take gave another queue, whatever the gather read.
- choice 7: the reason. In `status` and `queue`, `waits: another shipmaster queue runs this project: <file> (pid <pid>)`, or `...: <lock path>` with no pid (choice 5). In `status --json` the entry's `reason` is `other_queue`, with `holder` and `area` null and the same `text`. `queue` prints it as the wait line of item 036, once per change, as an area wait. A lock that cannot be taken is the project's problem, as for a project that cannot be read (item 030): `shipmaster queue: project <p> cannot be read: its queue lock cannot be taken: <why>; nothing fresh starts while it cannot`. In `status`, a lock that cannot be read makes the project unread: `its queue lock cannot be read: <why>`.
- choice 8: the read of `status`. The project waits when the lock is held and its text names another file than the one `status` reads, or when it is free, its text names another file, and that file's item locks of the text's project are held (choice 5). A listing of that file's item locks that fails is an error here too. `pending` and `wait` read the same view; `wait` treats the reason as any other wait it does not know (L3). `watch` and `item ready` do not read this lock, and do not change.
- choice 9: `run --queue=<file>`. The probe comes after item 026's checks of the queue file and the project, and before the queue folder is made, `--notify`, the discovery card gate and the item lock, so a refused run writes nothing. It refuses only when the lock is held and its text, a line shipmaster wrote, names another file than `<file>`'s canonical path, as ADR-018 says; a free lock never refuses, nor does a held lock whose text names no queue file, nor a lock that cannot be read. `--dry-run` reads no queue, as today (item 026). A queue's child gets the same check, since it is the same command line.
- choice 10: one new code, `project_in_other_queue`, at the end of `RefusalCode::ALL` (36 kinds). ADR-018 named it "roughly"; this item fixes it. Its `args` hold `project` (its name in `<file>`), `file` (the other queue's file) and `path` (the lock), keys that exist. `run` has no `--json`, so case 14 checks them.
- choice 11: Windows. The lock uses the same standard file locks as `queue.lock` (`File::try_lock` and `try_lock_shared`), with no OS branch. Native Windows is not built (ADR-011 stage 2); under WSL it is Linux. Not run here.
- choice 12: the locked cases that run two queue files on one project (ADR-018 decision 6 asks this contract to check them). Read: `find_queue_file.rs` runs `queue <file> --once` on `q1.toml`, `link.toml` (a link to `q1.toml`), `notify.toml` and `both.toml`, which share `p1`, one after the other; `status_stale_base.rs` reads `q2.toml` beside `q.toml` with `status` only; `item_ready.rs` writes `second.toml` and `home-project.toml` and runs no queue; `installation_queue.rs` and `installation_commands.rs` keep a listed file beside the installation file and run one queue at a time. None runs two queues on one project at once, and a kept text of another file whose item locks are free lets a queue go on as today. Run: all of them pass at the GREEN unchanged (fact 3).
- choice 13: two locked places change in place (fact 1): `every_kind_has_its_frozen_name` (`refusal_kinds.rs`) gets the new code and 36 kinds; the write set of spec-04 in `crates/shipmaster-cli/tests/fixtures/write_set.rs` lets the queue lane write `<G>/orq/queue-project.lock`. That fixture is how three locked cases of `queue_symlinked_refs.rs` check that `shipmaster queue` writes nothing outside spec-04's list; ADR-018 did not name it.
- choice 14: the item id is 163. The draft was written as 162, an id that another item took on 2026-12-24 before this file landed.

Decisions (each was open; this file does the recommended answer):
- (a) choice 3: the text also names the project's name in its file, against finding the other file's item locks by the project's path, which an item lock does not record, or taking every item lock of that file. Two files may name one repository differently, and the take must find that file's item locks of this repository. Decided 2026-12-23 by the owner's standing rule: the recommended answer, the name in the text.
- (b) choice 4: a project that another queue held at the last plan is tried again at each plan, against taking a lock only at the start and for a project added since. A running queue then picks up a project as soon as the other queue lets go of it. Decided 2026-12-23 by the owner's standing rule: the recommended answer, each plan.
- (c) choice 4: a queue whose startable entries all wait for another queue ends with its `done` line, as for every wait that no item lock of its own file explains, against staying alive until the other queue ends. `status` says why they wait, and `shipmaster start` starts it again. Decided 2026-12-23 by the owner's standing rule: the recommended answer, it ends.

Sources: ADR-018 (decisions 6 and 11, open question (h), "JSON documents"); ADR-011 (stage 2); items 026 (`run --queue`), 027 and 030 (item locks, `queue.lock`, the loop), 036 (wait lines), 064 and 135 (the plan), 068 (the write set), 143 (`start`'s probe) and 161 (A2); `docs/specs/spec-04-cli.md`, `spec-05-queue-and-limits.md` and `spec-06-environment-contract.md`.

## Discovery card

- Problem:
  - Two queue files that name one project both plan it: each starts items there, with item locks, slots, work-in-progress counts and areas kept in its own folder, so the limits and the area rule of spec-05 no longer hold. Nothing stops it today, for two typed files, or for a typed file and the installation queue (item 161, L5).
- Success signal:
  - With a queue of file A running on project P, a queue of file B that names P starts nothing in P, prints `waits: another shipmaster queue runs this project: <A> (pid <pid>)` for each Now entry of P, and starts the entries of its other projects; `shipmaster status <B>` shows the same reason, `other_queue` in JSON.
  - After A's queue stopped, B still starts nothing in P while A's children hold item locks of P, and takes P once they end.
  - `shipmaster run <P> <id> --worktree --queue=<B>` is refused with `project_in_other_queue` while A's queue runs, before it writes anything.
  - The lock's text names A's canonical path, P's name in A, the pid and the time.
- Out of this item:
  - `project add` and its look at the list for older binaries (item B); `queue import` (item C);
  - a hand `run --queue=<file>` started while no queue holds the project, and a queue run by an older binary, which takes no lock (ADR-018 decision 6, limits).
- Process:
  - RED stubs: in `shipmaster-core`, the module `project_lock` with `OtherQueue` (`new`, `file`, `pid`), `ProjectLockTake`, the traits `ProjectQueueLock` and `ProjectQueueRead`, and `project_in_other_queue_refusal` giving `Refusal::new("shipmaster", "not built yet", "", "")`; `refusal_code::PROJECT_IN_OTHER_QUEUE` and no `RefusalCode` variant; `WaitReason::OtherQueue`, with stub arms in `status.rs`; `ProjectFacts::with_other_queue` and `QueuePorts::with_project_locks`, each returning `self`. In `shipmaster-adapter-journal`, `ProjectQueueLockFile` (`new`, `path` giving an empty path, `held_by_other` giving `Ok(None)`, `take` giving `Ok(NoLock)`) and `ProjectQueueFiles` giving `Ok(None)`. A stub's unused argument takes a leading `_`.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: the GREEN without the new tests, the whole workspace (`cargo nextest run --workspace`): 1,955 tests, 1,951 passed and 4 failed: `every_kind_has_its_frozen_name` (35 kinds) and three cases of `queue_symlinked_refs.rs` (`symlinked_remote_origin_holds_fresh_without_fetching_or_moving_main`, `symlinked_local_main_file_holds_fresh_without_fetching_or_moving_main` and `a_symlink_outside_the_walk_still_fetches_and_holds_a_stale_base`), each with `shipmaster queue <file> --once wrote outside spec-04's list: p1/.git/orq/queue-project.lock`. That is how the write set was found (choice 13). No case that runs two queue files on one project failed (choice 12).
2. Run: at the RED commit of the third gate, f715d23, the whole workspace: 1,973 tests, 1,955 passed and 18 failed: the 18 cases of this item that fail at RED, each for the reason its row gives: cases 1 (`queue <B> --once` prints `started p1 902 (fresh)`), 2 and 3 (no lock file), 4 (`p1 902` has no reason `other_queue`), 5 (the run goes on to `shipcraft status` and is refused there), 7 to 12 (no take is made: the loop starts `p1` items, or prints no problem line), 13 (`p1 901` waits for the discovery card, `p1 906` for the area of 902 and `p1 909` as started already, not for the other queue), 14 (the stub's text), 15 to 17 (`path()` is empty, or `take` gives `NoLock`), 18 (a take through a link is not an error) and 19 (35 kinds). Case 6 passed (the control); so did the three write-set cases of case 20, since on main the queue writes no lock. In that run one older case also failed, `two_starts_at_once_give_one_queue` of `queue_start.rs` (item 143): it timed out waiting for a pipe while the machine was loaded; it passed three runs of its own at the same commit, and passed at the GREEN. `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. The RED commit ec3db4b differs from f715d23 only by the rows appended to cases 4, 13, 14 and 15, after each case's first failing check: there the affected test binaries (`project_queue_lock` of the CLI and of the journal adapter, `queue_project_lock`, `refusal_kinds` of the core and of the arch tests, and `queue_symlinked_refs`) ran 27 tests, 18 failed, the same 18 at the same checks as at f715d23, and 9 passed. `cargo fmt --check` and clippy with `-D warnings` passed.
3. Run: at the GREEN commit, 4194fbd, the whole workspace passed: 1,973 tests, the 1,955 of the base and the 18 new cases (cases 19 and 20 changed in place). The test files at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed.
   At 3b9f0fb, on main at 407ec9e, the whole workspace: 1,979 tests, 1,961 passed and 18 failed, the same 18. `cargo fmt --check` and clippy passed.
   At 1f56f7d the whole workspace passed, 1,979 of 1,979, and so did `cargo fmt --check` and clippy.
   With the rows of the fourth check (0448352 and d71b151) only the affected test binaries ran: the same 18 of 27 tests failed at the RED, and all 27 passed at the GREEN, 5 runs of 5.
4. Run: thirty-three changes to the GREEN, each run against this item's three new files and `refusal_kinds.rs`, then put back; each failed at least one case:
   - takes only at the first plan: cases 9, 10 and 11;
   - never lets go of a project the file no longer names: case 11;
   - the reason without its pid: cases 1 to 5, 8, 10, 13 and 14;
   - the other queue's facts applied to every project of the file: case 8;
   - `run` probes only a relative `--queue=` value: case 5 (the typed absolute and the child's form);
   - no look at the other file's item locks: cases 2, 3 and 16;
   - `run` compares the lock's text with the `--queue=` value as typed, not with the reader's canonical path: case 5 (the row of `qb/../qa/a.toml`). The written text is the queue reader's canonical path, which case 2 reads after a start by a relative path;
   - the other file's item locks looked up by this file's project name, not the text's: cases 3 and 16;
   - a second name of the same file for the same repository counted as another queue: case 15;
   - the run's probe after the queue folder is made, as in the first gate: case 5 (the folder is there);
   - the run refuses on a held lock whose text names no queue file, as in the first gate: case 5 (its `not json` row);
   - the check of choice 6 skipped for an entry with a kept checkout: case 13 (`p1 906` waits for the area of 902);
   - the check placed before step 4 (an ended row that needs a person), for Now entries: case 13 (`p1 907` and `p1 908` wait for the other queue);
   - the check placed before step 8 (the resume rule), for Now entries: case 13 (`p1 908` waits for the other queue);
   - the check placed after step 10: case 13 (`p1 909` is started already);
   - the check placed after the card and stale-base steps: case 13 (`p1 901` waits for the card, `p1 909` is started already);
   - `status` reads a lock it cannot read as free: case 4 (its last row);
   - `OtherQueue::text` keeps control characters in the file: cases 13 and 14 (their last rows);
   - a take counts a lock held under the same file by another pid as its own: case 15 (its last row);
   - a take ignores a listing of the other file's item locks that fails: case 16 (its last row);
   - `status` waits on the file that the lock's own text names: case 16;
   - `run` refuses on a lock it cannot read: case 5 (its last row);
   - the folder `orq` made with the default mode: case 15;
   - the probe tries an exclusive lock, so two reads at once report a queue: case 17;
   - a take does not cut the older, longer text: case 15;
   - a plan takes before it lets go, so a project renamed in the file loses its lock: case 11;
   - the wait line printed at each plan: case 10;
   - `holder` set in `status --json`: case 2;
   - the run's probe after `--notify` or after the card gate: case 5;
   - the item locks listed before the takes: case 7;
   - `--once` lets go after its plan, while its children run: case 7;
   - `status` takes a listing of the other file's item locks that fails as no lock held: case 16;
   - `wait` reads no project lock: case 2.
5. Run: against main at 79a71f4, the RED and the GREEN together add 498 product lines and remove 37 (`git diff --numstat` over `crates/*/src`): the journal adapter 235 (`queue_lock.rs` 231, of which about 40 move `open_to_read` out of `QueueLockFile` so both locks use it, `lib.rs` 4), the core 219 (`project_lock.rs` 97, `queue_loop.rs` 57, `status.rs` 40, `queue.rs` 18, `lib.rs` 7) and the app 44 (`queue.rs` 26, `rules.rs` 15, `read.rs` 3). The RED's stubs are 108 of the added lines. At the factor 1.36 that is 677 expected lines, under the limit of 735, and above ADR-018's estimate of 300 to 400.
6. Read: the locked `queue_lock.rs` cases of item 030 call `QueueLockFile::new`, `take`, `probe`, `holder` and `folder`; their signatures do not change (the GREEN moves the body of the private `open_to_read`). `QueuePorts::new`, `StatusPorts::new` and the port traits keep their signatures; the new ports come through `with_project_locks` and `with_queue_read`, off by default, so the locked core cases of the loop keep their lines.
7. Run: no case sleeps for a time it then asserts. The CLI cases keep a queue alive with an item lock the case holds (pid 4242), wait up to 30 s for its `waiting for item locks` line, and stop it with SIGTERM; each case runs in about 1 to 2 s. The core cases run the loop on a fake clock. Case 17 holds a shared lock for 200 ms and expects a take to wait for it, and expects a take to give up after at least 500 ms on a reader that never lets go (20 tries 50 ms apart). At the third gate, the three new files passed 10 runs out of 10 one after the other, and 9 out of 9 as three rounds of three copies at once, while a whole-workspace run went on beside them. At 4194fbd, with the new rows, they passed 10 runs out of 10 one after the other.

## Behavior

### The queue (item 030's loop)

Step 0 of each plan, before the item locks are listed (choice 4):
1. Let go of each held project lock whose project the file no longer names.
2. For each project the file names, in file order, that this queue does not hold: take its lock (choice 5). Taken: held until step 1 lets it go or the queue ends. Another queue: its Now entries wait (choice 6), and the lock is tried again at the next plan. No git common dir: nothing. An error: the project's problem (choice 7).

Then item 030's plan as today, with the facts of step 2 applied. The wait line of item 036 is printed for `other_queue` as for an area wait.

### `status` and its readers

As choice 8. The text line of an entry is `now <project> <id>: waits: another shipmaster queue runs this project: <file> (pid <pid>); areas <areas>`.

### `run --queue=<file>`

As choice 9.

### Docs (the GREEN's edits)

Only the sentences this item makes false, or the lists it extends:
- `docs/specs/spec-04-cli.md`: a new bullet after "With no file (item 161): ...": "One queue per project (item 163, ADR-018 decision 6): `shipmaster queue` holds `<G>/orq/queue-project.lock` of each project its file names while it plans it, taken before its first plan, and at each plan for a project it does not hold yet; it lets go of a project its file no longer names. The lock's text is one JSON line: `v` 1, `file` (the queue file's canonical path), `project` (the project's name in that file), `pid` and `since`. A project whose lock another file's queue holds, or whose free lock names another file whose `<file>.orq/items/<project>-*.lock` (by the text's project name) one holds, starts nothing in this queue: each of its Now entries that would start or wait for another reason prints `waits: another shipmaster queue runs this project: <file> (pid <pid>)`, also in `shipmaster status` (`reason` `other_queue`); nothing else in the file waits. A lock that cannot be taken makes the project unread. `shipmaster run --queue=<file>` refuses, exit 1, code `project_in_other_queue`, when the lock is held and its text names another file: `shipmaster refused: project <project> is planned by another shipmaster queue: <file> (pid <pid>)`."; and the list of shipmaster's own files starts with "`<G>/orq/queue-project.lock`, written by `shipmaster queue` only (item 163);".
- `docs/specs/spec-05-queue-and-limits.md`, a new bullet before "The queue does not start the same item twice in one process": "One queue plans a project at a time (item 163, ADR-018 decision 6): each `shipmaster queue` holds the project's `<git-common-dir>/orq/queue-project.lock` while its file names the project. A project another queue file's queue holds, or whose children (item locks in that file's folder) still run after that queue stopped, starts nothing here; its Now entries wait with `another shipmaster queue runs this project: <file> (pid <pid>)`. A `shipmaster run --queue=<file>` on a project whose lock another file's queue holds is refused. A hand run started while no queue holds the project still counts only against its own file's slots."
- `docs/specs/spec-06-environment-contract.md`, the write set's git common dir: "`orq/journal.jsonl`, `orq/items/<item>/packs/` and `orq/queue-project.lock` (item 163)".

README does not change: it names no lock of the queue.

## Frozen interface

The texts, exits, codes, the lock's path and text, and the status document below are frozen. So are the Rust names that the tests call:

```rust
// shipmaster_core (module project_lock)
pub struct OtherQueue; // Debug, Clone, PartialEq, Eq
impl OtherQueue {
    pub fn new(file: &str, pid: Option<u32>) -> Self;
    pub fn file(&self) -> &str;
    pub fn pid(&self) -> Option<u32>;
}
#[non_exhaustive]
pub enum ProjectLockTake { Taken(QueueLockGuard), Other(OtherQueue), NoLock }
pub trait ProjectQueueLock { // the loop's port; never gains a required method
    fn take(&self, project: &QueueProject, file: &Path, since: Timestamp)
        -> Result<ProjectLockTake, ToolError>;
}
pub trait ProjectQueueRead { // status's port; never gains a required method
    fn other_queue(&self, common_dir: &Path, file: &Path) -> Result<Option<OtherQueue>, ToolError>;
}
pub fn project_in_other_queue_refusal(project: &str, file: &Path, other: &OtherQueue, lock: &Path)
    -> Refusal;
// shipmaster_core::refusal_code, after INSTALLATION_QUEUE_MISSING
pub const PROJECT_IN_OTHER_QUEUE: &str = "project_in_other_queue";
// RefusalCode gains ProjectInOtherQueue at the end of ALL (36 codes).
// WaitReason gains OtherQueue(OtherQueue).
impl ProjectFacts { pub fn with_other_queue(self, other: OtherQueue) -> Self; }
impl QueuePorts<'a> { pub fn with_project_locks(self, locks: &'a dyn ProjectQueueLock) -> Self; }

// shipmaster_adapter_journal
pub struct ProjectQueueLockFile;
impl ProjectQueueLockFile {
    pub fn new(common_dir: &Path) -> Self;          // <common_dir>/orq/queue-project.lock
    pub fn path(&self) -> PathBuf;
    pub fn held_by_other(&self, file: &Path) -> Result<Option<OtherQueue>, ToolError>;
    pub fn take(&self, project: &str, file: &Path, since: Timestamp)
        -> Result<ProjectLockTake, ToolError>;
}
pub struct ProjectQueueFiles; // impl ProjectQueueRead
```

The lock's text, one line (choice 3):

```text
{"file":"<canonical queue file>","pid":<pid>,"project":"<name in that file>","since":"<YYYY-MM-DDTHH:MM:SS.mmmZ>","v":1}
```

The wait reason, in `queue`'s wait line, `status`'s text and `status --json`'s `text` (`reason` `other_queue`):

```text
shipmaster queue: <project> <id> waits: another shipmaster queue runs this project: <file> (pid <pid>)
now <project> <id>: waits: another shipmaster queue runs this project: <file> (pid <pid>); areas <areas>
```

The refusal of `run --queue=<file>`, on stderr in three lines, exit 1, code `project_in_other_queue`, `args` `{"project": "<name>", "file": "<other file>", "path": "<G>/orq/queue-project.lock"}`:

```text
shipmaster refused: project <project> is planned by another shipmaster queue: <other file> (pid <pid>)
Why: <G>/orq/queue-project.lock is held by the shipmaster queue of <other file>, and one shipmaster queue plans a project at a time; this run would take its item lock and slots in <file>.orq
Next: run the item from that queue, or wait for it to end, or run shipmaster run without --queue
```

`<file>` is the canonical path of the run's queue file. Control characters are dropped from every path and name in these texts.

The queue's line for a lock that cannot be taken:

```text
shipmaster queue: project <project> cannot be read: its queue lock cannot be taken: <why>; nothing fresh starts while it cannot
```

Facts that keep the RED right:
- The names that exist only once the RED's stubs are there are those of the Rust block above. Everything else is the GREEN's choice (in the prototype: `RefusalCode::ProjectInOtherQueue`, `OtherQueue::text`, `StatusPorts::with_queue_read`, `ProjectQueueLockFile::other_queue`, the app's `ProjectLocks`).
- The CLI cases build their fixture on `crates/shipmaster-cli/tests/fixtures/run_support.rs`, as item 161's do: two queue files `qa/a.toml` and `qb/b.toml` beside the project, a second repository `p2`, fakes of `gh`, `codex`, `claude` and `shipcraft` that record any call (no case may call one), and `SHIPMASTER_HOME` from `clean_command`.
- A held item lock is the case's own: `<file>.orq/items/<project>-<id>.lock` with pid 4242, held by the case, which keeps a background queue waiting and a run refusing before it calls a tool.
- Case 6 passes at RED: it is the control.

Unchanged: `shipmaster queue` and `start` given one file and no other queue on its projects; `queue.lock` and one queue per file (item 030); the run lock; the item locks and slots; `status` of a project no other file's queue plans; every usage line, key and document version; a project with no git common dir.

## Acceptance criteria (countable)

The cases are 1 to 22. Cases 1 to 18 are new; 19 and 20 are locked places changed in place; 21 and 22 are new and came with a second RED on the item's branch, after the review of PR 264 (Second RED).

In `crates/shipmaster-cli/tests/project_queue_lock.rs` (new):

1. `two_queue_files_never_start_items_of_one_project_together`: `qa/a.toml` and `qb/b.toml` both name `p1`; the case holds A's item lock of 901, so `queue <A>` keeps running with `waiting for item locks: p1/901`; `queue <B> --once` prints exactly the wait line of `p1 902` naming A's canonical path and that queue's pid, then `done (--once)`, exit 0, and B has no log of 902. The gap on main. Fails at RED: B starts `p1 902`.
2. `the_lock_names_the_canonical_file_the_project_pid_and_time_and_status_prints_the_wait`: A names the project `pa` and is started as `queue ./a.toml` from its folder: the lock's text has `v` 1, `file` A's canonical path, `project` `pa`, the queue's pid, a `since` of 24 characters ending in `Z`, and no other key, and the lock is held; `status <B>` text and JSON give `p1 902` the reason (`other_queue`, the same `text`); `status` of A by its absolute path and by `qb/../qa/./a.toml` shows no such reason; after SIGTERM the lock is free and its text kept, and `p1 902` still waits while A's item lock of `pa` is held, then can start once it is let go; while A's queue holds the lock, the entry's `holder` and `area` are null in the JSON, and `wait <B> p1 902` with `SHIPMASTER_POLL_MS=250` exits 12 with a stdout that starts with `p1 902: stopped: <the reason>; `. Fails at RED: no lock file.
3. `the_other_files_children_keep_the_project_after_its_queue_ended`: `queue <A> --once` with an empty Now leaves the text naming A; an item lock `p1-903` in A's folder (B's name, not A's) does not hold the project; with A's item lock of `pa-901` held, `queue <B> --once` prints the wait line with the kept pid and `done (--once)`, leaves the lock free and its text byte for byte, and `status <B>` gives `other_queue`; once it is let go, `p1 902` can start; with B's own item lock of 902 held, `queue <B> --once` prints only its done line and the text names B and `p1`. Fails at RED: no lock file.
4. `only_the_project_another_queue_holds_waits`: B names `p1` and `p2`; with A running on `p1`, `status <B>` gives `p1 902` `other_queue` and `p2 905` `can_start`; `queue <B>`, kept running by B's item lock of 905, prints the wait line of `p1 902`, holds `p2`'s lock (its text names B and B's pid), and leaves `p1`'s text naming A; then, with a link in place of `p1`'s lock, `status <B>` gives `project p1 <path>: cannot be read: its queue lock cannot be read: ...`, `p1 902` the reason `project_unread`, and the link's target keeps its bytes. Fails at RED: no reason.
5. `a_run_given_a_queue_file_refuses_a_project_another_queue_holds`: with A running on `p1`, `run . 902 --worktree --queue=../qb/b.toml` from the project, `run <project> 902 --worktree --queue=<B>` and the child's form with both paths canonical, from B's folder, each give the three lines, exit 1, nothing on stdout, and B's folder `qb/b.toml.orq` is not made; `run <project> 901 --worktree --queue=<A spelled qb/../qa/a.toml>` goes on to A's item lock refusal (pid 4242); after SIGTERM, with B's item lock of 902 held: with the lock free and its text naming A, and with the lock held by the case under the text `not json`, `run ... --queue=<B>` goes on to B's item lock refusal; with a link in place of the lock it goes on to the same refusal, and the link's target keeps its bytes; while A runs, the same three lines also with `--notify=/no/such/program`, and with `card_gate = true` on `p1` in B (902 has gaps in its card), and still no `qb/b.toml.orq`. Fails at RED: the run goes on to `shipcraft status`.
6. `inside_an_agent_session_no_queue_takes_a_project_lock`: with `SHIPMASTER_SESSION` and with `ORQ_SESSION`, `queue <A> --once` and `start <A>` give the session refusal, exit 1, and `<G>/orq` is not made. Passes at RED (the control).

In `crates/shipmaster-core/tests/queue_project_lock.rs` (new), the loop on a fake clock and fake ports:

7. `the_queue_takes_each_project_before_it_plans_and_lets_go_when_it_ends`: two projects: one take each, with the canonical file and the wall time, both before the first gather; both started; both let go before `queue_loop` returns, after the last start; both takes come before the first listing of the item locks, and both let go come after the last child ended. Fails at RED: no take.
8. `a_project_another_queue_plans_starts_nothing_and_the_others_start`: `p1`'s take gives another queue (`/q/other.toml`, pid 77) while the gathered facts say nothing of it: `p1 901` is not started and its wait line is printed; `p2 902` is started; only `p2` is let go. Without `--once`, a file whose only entry waits for another queue prints that wait line and its `done` line and ends `Idle` (decision (c)). Fails at RED: `p1 901` starts.
9. `a_project_added_to_the_file_is_taken_at_the_next_plan`: the file gains `p2` at the 30 s read: `p2` is taken after that read and before `p2 902` starts; two takes in all. Fails at RED: no take.
10. `a_project_held_elsewhere_is_tried_again_at_each_plan`: `p1`'s take gives another queue until 30 s: the wait line, then one more take at the 30 s plan, which takes it, and `p1 901` starts then; in a second run, where the other queue holds `p1` until 60 s and an item lock keeps the queue alive, the wait line is printed once over the plans at 0 s and 30 s. Fails at RED: `p1 901` starts at once.
11. `a_project_taken_out_of_the_file_is_let_go_at_the_next_plan`: the file drops `p2` at the 30 s read: `p2` is let go after that read and before that plan's gather; `p1` only when the queue ends; in a second run, where the 30 s read drops `p2` and adds `p3`, `p2` is let go before `p3` is taken. Fails at RED: no take.
12. `a_lock_that_cannot_be_taken_starts_nothing_fresh`: `p1`'s take fails: the problem line of choice 7, and nothing starts, `p2` included. Fails at RED: both start.
13. `another_queue_holds_every_now_entry_of_its_project_only`: `plan_queue_failing_closed` with `p1` card-gated, its facts stale and naming another queue: `p1 901` (fresh, with no card, a stale base and an area held too) waits with `OtherQueue`, `p1 902` with an item lock runs, `p1 903` in Next is `NotInNow`, `p2 904` can start; `p1 906`, a kept checkout that would resume (red 1 refused, red 2 `ok`), waits with `OtherQueue`; `p1 907`, a branch with no checkout, waits for a person (`BranchExists`); `p1 908`, a checkout with no rows, waits for a person (`NoRows`); `p1 909`, which this queue started already, waits with `OtherQueue`; `wait_reason_text` with and without a pid, and it drops control characters from the file. Fails at RED: `p1 901` waits for the card.
14. `the_run_refusal_names_the_other_queue_with_its_code_and_args`: `project_in_other_queue_refusal`: the three lines, the code, and `args` `project`, `file` and `path` in that order; given control characters in the project, both files and the lock path, the same three lines. Fails at RED: the stub's text.

In `crates/shipmaster-adapter-journal/tests/project_queue_lock.rs` (new):

15. `a_take_writes_the_file_its_project_name_the_pid_and_since_and_holds`: on a common dir with no `orq`: `path()`; a take makes the file (mode 0600) with the five keys and holds it; `held_by_other` and `ProjectQueueFiles` give this process under another file and nothing under the same file; a take for another file gives another queue; a take under a second name of the same file is taken, and leaves the lock held and the text as it was; the release keeps the text and frees the lock; a take for the other file then rewrites it; a lock held under the same file by another pid gives that file and pid, and keeps its text; the folder `orq` has mode 0700; a take with a long project name and then one with a short name leaves one JSON line with the short name. Fails at RED: `path()` is empty.
16. `a_take_waits_while_the_children_of_the_file_its_text_names_hold_the_project`: a kept text naming A and `pa`: item locks `p1-901` and `pa-2-901` in A's folder do not hold the project; `pa-901` does: `other_queue` gives A, `held_by_other` gives nothing (the lock is free), and B's take gives A with the kept pid, leaves the lock free and the text byte for byte; `other_queue` for A gives nothing; A's own take passes; once `pa-901` is let go, B's take writes `p1`; a take whose listing of the other file's item locks fails (its `items` is a file) is an error, and leaves the lock free and its text as it was; with that listing failing, `other_queue` for B is an error too. Fails at RED: `NoLock`.
17. `a_read_creates_nothing_and_a_take_waits_for_a_reader_only`: the reads make no `orq` folder; a take waits for a shared lock let go after 200 ms; on a reader that never lets go it gives the lock's path with no pid after at least 500 ms; a holder whose text is not JSON gives the same, to `held_by_other` and to a take; while a reader holds a shared lock, `held_by_other` and `other_queue` for another file give nothing. Fails at RED: `NoLock`.

18. `a_link_in_place_of_the_lock_or_its_folder_is_refused`: with `orq/queue-project.lock` a link to a file, a take and `held_by_other` are errors and the file keeps its bytes; with `orq` a link to a folder, a take is an error and that folder stays empty. Fails at RED: `NoLock`.

Changed in place:

19. `crates/shipmaster-core/tests/refusal_kinds.rs`, `every_kind_has_its_frozen_name`: `project_in_other_queue` after `installation_queue_missing`, and 36 kinds. Fails at RED: 35.
20. `crates/shipmaster-cli/tests/fixtures/write_set.rs`: the queue lane's write set gains `<project>/.git/orq/queue-project.lock` (choice 13). Its three locked users in `queue_symlinked_refs.rs` pass at RED, and fail at the GREEN without it (fact 1).

### Second RED (2026-12-25)

The review of PR 264 found two gaps that this file did not state: a project whose `path` changes kept the old repository's lock, and a project renamed in its file lost the protection of the children of its old name. The first was fixed on the branch with no test; the second needs the rule added to choice 5. The review also found that two tests of the journal adapter's file can share a folder when they run as threads of one process.

21. `a_renamed_project_waits_for_the_children_of_its_old_name`, in `crates/shipmaster-adapter-journal/tests/project_queue_lock.rs`: a kept text naming A and `old`, with A's item lock `old-901` held: a take for `new` in A gives another queue, A with the kept pid, and leaves the lock free and the text byte for byte; `other_queue` for B still gives A; a take for `old` in A passes; an item lock of `new` or of a third project does not hold it. Once `old-901` is let go, the take for `new` passes and writes `new`. A listing that fails is an error that leaves the lock free and the text as it was. Fails before its GREEN: the take passes at once.
22. `a_project_whose_path_changes_lets_go_of_the_old_lock_and_takes_the_new`, in `crates/shipmaster-core/tests/queue_project_lock.rs`: the 30 s read gives `p1` another `path`: `p1` is let go after that read, then taken again with the new path, both before that plan's gather. Passes at this RED (a control: the fix is on the branch).

In the same RED, `Fixture::new` of the journal adapter's test file gives each test a folder of its own: a counter of the process in the name, and `fs::create_dir`, which fails on a folder that exists. The interface does not change.

### Locked cases

The gate ran the whole workspace at the RED and at the GREEN (facts 2 and 3); only cases 19 and 20 of the older files changed, in place. Near this item, and as they are: `queue*.rs`, `status*.rs`, `pending*.rs`, `wait.rs`, `run_queue.rs`, `run_item_lock*.rs`, `run_refusal_writes_nothing.rs`, `find_queue_file.rs`, `installation_queue.rs`, `installation_commands.rs`, `item_ready.rs`, `json_names.rs`, `json_errors.rs`, `json_snapshots.rs` and `session_guard_names.rs` of the CLI; `queue_loop*.rs`, `queue_wait_lines.rs`, `queue_plan*.rs`, `queue_stale_base.rs`, `queue_stop.rs`, `status_view.rs`, `wait.rs` and `refusal_kinds.rs`' other cases of the core; `queue_lock.rs`, `queue_lock_probe.rs`, `item_lock_list.rs` and `queue_edit_lock.rs` of the journal adapter; the arch tests.

| Boundary | Cases |
|---|---|
| Two queue files on one project | 1, 4, 8 |
| The lock's text, canonical path and name | 2, 15 |
| The other file's children, and those of an old name | 3, 16, 21 |
| Taken at the start, for an added project, at each plan, for a changed path; let go | 7, 9, 10, 11, 22 |
| Only that project waits | 4, 8, 13 |
| A lock that cannot be taken or read; a holder that wrote no line of shipmaster's | 4, 5, 12, 16, 17 |
| Control characters in the reason and the refusal | 13, 14 |
| A link in place of the lock or its folder | 18 |
| `run --queue` | 5, 14, 19 |
| Inside a session | 6 |
| The write set | 20 |

## Limits and open points for later items (not tested here)

- L1: a hand `run --queue=<file>` started while no queue holds the project counts only against its own file's slots until it ends, and a queue run by an older binary takes no lock (ADR-018 decision 6). The run's probe is a probe: a queue can take the lock right after it.
- L2: a lock held by a holder whose text is not a line shipmaster wrote (an older binary of a later format, or any other program) names the lock's path and no pid. The run does not refuse on it (choice 9); the queue does not start there.
- L3: `wait` reads `other_queue` as a wait it does not know (item 144's `OtherWait` row), and `pending` lists nothing for it.
- L4: when two names of one file point to one repository, the second counts as held by the first (choice 5); if the first leaves the file, the lock is let go though the second is still named, until the next plan takes it again.
- L5: a queue file whose canonical path is not UTF-8 is written in the text with replacement characters, and compared the same way.
- L6: the gate ran on macOS only. No case branches on the OS; native Windows is not built (choice 11).
- L7: the GREEN does not count a text whose `file` is not an absolute path as a line shipmaster wrote. This file does not state it and no case checks it; shipmaster writes only canonical paths.
- L8: a take gives up on a reader that never lets go after 20 tries; case 17 checks that it waits at least 500 ms, and no case bounds it from above.

## Pre-RED gate

- Anchor: 407ec9e
- Result: passed
- Cases: 22
- Product lines: 498
- Adversarial check: 407ec9e

The check's last round found gaps in the tests only, and its rows close them (Status, fact 4).

On 407ec9e, the RED commit failed 18 of the 20 cases, each for the reason its row gives, and the control and the write set passed (fact 2); the GREEN passed all 20 and the whole workspace, 1,979 of 1,979 (fact 3).

## Expected size

22 cases: 20 new and 2 changed in place; 2 of the new ones are controls. The cap is 24. At the first RED, 18 fail; at the second, 1. The pre-RED gate ran cases 1 to 20 only.

Product lines, measured against main at 79a71f4, without tests and docs: 498 added and 37 removed (fact 5), 677 at the factor 1.36. Tests: 1,353 lines in three new files (535, 562 and 256), and 6 added and 1 removed lines in two older files. Docs: 4 changed lines in three files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the read of `status` and its reason text become an item of their own, to land after this one: this item keeps the lock, the loop's takes and the run's refusal (cases 1, 5 to 12, 14 to 20), and the next one adds `ProjectQueueRead` and the status reason (cases 2 to 4 without their status checks, and 13).

## For the desktop app

> Nothing changes for the app while one queue runs per project. A `shipmaster-status` entry may now have `reason` `other_queue`, with the reason in `text` (`waits: another shipmaster queue runs this project: <file> (pid <pid>)`); no key and no version changes. The app shows `text` as it shows the other reasons.
