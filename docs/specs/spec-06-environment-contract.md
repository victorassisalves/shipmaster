# Spec 06: environment contract (0.2)

Tags: spec, v0.2

What shipmaster promises in a hostile but legal environment: odd argv bytes, symlinks, failing hooks, signals, relative paths, and files where folders are expected. The contract is the oracle for a hostile-environment matrix: each rule below says what a test checks.

On 2026-12-09 the owner accepted every recommended default of the contract draft. Each point gives the rule as decided, what main `a39c229` does that breaks it, and the item that enforces it. The escapes are defects that passed review and were found later by a probe; each was rechecked on main `a39c229`, which is the pre-fix sha for every one of them except D10-poc057, whose record names its own. Every enforcing item fixes shipped behavior, so its RED runs `shipcraft red --fix` with the release that shipped the defect.

| Item | Escapes | Point |
|---|---|---|
| 055 (E1): after a signal shipmaster starts no new step, even with a blocked stderr | pr13-b858b2475231-F1 | 4 |
| 056 (E2): a file named as the project is not a Shipcraft project | pr8-ce87472bf484-F3, pr8-65711026657a-F2 | 7 |
| 057 (E3): a non-UTF-8 argument gets usage or a refusal, never a panic | pr8-65711026657a-F1 | 1 |
| 058 (E4): shipmaster resolves the agent program itself, and a found program that cannot start is Failed | pr10-ab0a0a741908-F1, pr10-ab0a0a741908-F3 | 6 |
| 059 (E5): a git step that fails after it changed the repository says so | pr11-c269bad37561-F1 | 2 |
| 060 (E6): a symlinked `<project>.orq` | pr24-8caf67c1f4fc-F1 | 5 |
| 061 (E7): a symlinked `refs/remotes/origin` holds the base, and `main` never moves | pr46-fc32c57b9eae-F1 | 5 |
| 062 (E8): the replay cap refusal counts the journal | pr27-f74be279a81f-F1 | 8 |
| 063 (D10-poc057): a closed stderr or stdout keeps shipmaster's exit code | D10-poc057 | 1 |

Line numbers below are at `a39c229`. Each point's first Today lines describe `a39c229`, before its enforcing item; every item in the table above has merged, and what one left open is named in its point's Enforced by line.

## Platforms

Rule (ADR-011): macOS and Linux are supported, and the contract's tests run on both. Windows is supported only through WSL, where shipmaster is a Linux program; native Windows comes in stages.

Today:
- CI runs the full suite (`cargo nextest run --workspace`) on `ubuntu-latest` and on `macos-latest` (check `test-macos`) on every PR (item 076). Every hostile-environment case of this spec runs on both.
- A `windows-latest` job (`windows-core`) runs `cargo check --workspace` and `cargo test -p shipmaster-core` (items 076, 083, 077 and 091). The core joins the path parts it builds with `/` on every OS, so its tests pass there.
- The whole workspace compiles on Windows (item 091): every OS-specific operation is in `shipmaster-platform` (items 077 and 091), and there it refuses with `not supported on Windows yet; use WSL`. git, gh and shipcraft run with a deadline, 5 minutes, or 60 minutes for a command that may run hooks or tests; a deadline stops the command and the processes it started, and refuses with the code `command_deadline` (items 078 and 101); each output keeps its first and last 8 MiB (item 101).
- On Windows, shipmaster runs under WSL, with WSL paths.

## Behavior

### 1. No panic on any input

Rule:
- shipmaster never exits 101. Every way a command ends is one of: 0, a refusal (1), usage (2), or a signal (128 + n), as spec-04's exit codes say.
- A command word that is not UTF-8 is a usage error: the usage line and exit 2.
- A flag name that is not UTF-8 is a usage error, as an unknown flag is. A numeric flag value that is not UTF-8 (`--ci-cap`, `--review-cap`, `--merge-wait`) follows that command's usage rule for a bad value.
- A value that is not UTF-8 (a project path, a queue file, an item id, `shipmaster answer`'s file, entry id or choice (item 073), or a path given to `--queue` or `--notify`) is refused in three lines, exit 1. Under `--json` of `shipmaster status`, `shipmaster pending`, `shipmaster report` and `shipmaster answer`, it is the `shipmaster-error` document on stdout with code `argument_not_utf8`, stderr empty (item 082). This matches item 025, which refuses a non-UTF-8 session folder, and item 003 choice 9, where a failure that is not usage is a refusal with exit 1. For `shipmaster run --queue`, spec-04 makes an `<item>` that is not an item id a usage error (exit 2); a non-UTF-8 `<item>` is refused (exit 1) before that check, since it cannot be read as an id at all.
- After `shipmaster item`, the subcommand word is a command word, and a value is a word in a slot its subcommand takes (`check` and `ready` take `<project>` and `<id>`, `new` also `<slug>`). A non-UTF-8 subcommand word, a word after a subcommand that does not exist and a word past the last slot are usage, exit 2 (item 155).
- shipmaster reads its arguments as `OsString` and decides per argument. `std::env::args` is banned in the workspace through clippy's `disallowed-methods`, so the class stays closed.

Today: any non-UTF-8 argument panics in `std::env::args()` before dispatch and shipmaster exits 101 (`crates/shipmaster-cli/src/main.rs:1226`; pr8-65711026657a-F1).

Enforced by: item 057 (E3), including the clippy ban, for argv; item 073 for `shipmaster answer`'s arguments; item 063 (D10-poc057) for a failed write to stderr or stdout; item 075 for `unwrap`, `expect` and `panic!` in product code (clippy forbids them at each product crate root). Item 057 freezes the refusal's three lines.

### 2. A refusal describes the state it leaves

Rule:
- A refusal before any write leaves nothing.
- After a write step fails, shipmaster reads the state before it refuses. When the change happened anyway (for example a post-checkout hook exits non-zero after `git switch -c` created and checked out the branch), the refusal is the one for the state it leaves, not the one for before the write.
- `git switch -c`: when the item branch is checked out after the failure, the refusal keeps git's detail as its Why and uses the after-the-branch Next line of item 006 choice 17: `Next: set aside the session's files (git stash push --include-untracked), then git switch <base> && git branch -D <branch> to start over (this drops any commit on <branch>), or finish the item by hand on <branch>`. When the read fails or the branch is not checked out, the before-the-branch refusal stands.
- `git worktree add -b` (with `--worktree`): when the branch or the worktree record exists after the failure, the refusal's Next line names what exists and how to remove it, in the form of item 017's kept line (`git worktree remove <W> && git branch -D <B>`, with its loss stated). Item 059 freezes the exact text.
- shipmaster does not roll back. Rollback (undo what git did, judged by state) can follow later if the owner wants strict atomicity.

Today: a post-checkout hook that fails after `git switch -c` leaves the branch checked out, yet shipmaster gives the before-the-branch Next line (`crates/shipmaster-core/src/lib.rs:1582-1586`, as item 006 step 11 says; pr11-c269bad37561-F1).

Enforced by: item 059 (E5), for both `git switch -c` and `git worktree add -b` (whose refusal today only says to delete the folder), with the amendment to item 006 step 11 and item 017. Item 156 (E42) moves the checkout's checks of the main lane before the run lock and the journal, when no run holds the lock.

### 3. The declared write set

Rule:
- spec-04 holds one list of everything shipmaster writes. shipmaster writes nothing outside it.
- A write that would land outside the list, for example through a symlink, is refused before it happens. Detecting it afterwards is not enough.
- The list must hold at least the following. It is a starting list, and the item that adds it checks it against every write site first:
  - In the project: the item branch, commits on it, the stash during a wrong-test repair, and `refs/remotes/origin/main` (the base fetch changes only remote-tracking refs, spec-05).
  - In the git common dir: `orq/journal.jsonl`, `orq/items/<item>/packs/` and `orq/queue-project.lock` (item 163). In the checkout's own git dir: `orq/run.lock`.
  - On the remote: the push of the item branch, the PR that `shipcraft pr` opens and updates, and the rerun of an Actions run's failed jobs that spec-04 bounds (item 137).
  - Next to the main checkout: `<main checkout>.orq/item-<id>` (item 017) and `<main checkout>.orq/draft-<id>` (item 050).
  - Next to a queue file: `<file>.orq/` with its locks, logs, item locks and slot files (spec-05).
  - Temporary folders: each claude session's own `orq-c<pid>-<n>` folder (item 046) and the PR body folder `orq-pr-body-*`.
  - In the home folder: `$HOME/.shipmaster/queues` and its folder, written by `shipmaster queue` only (item 142).
  - Through `shipcraft`: what `shipcraft red` (with `--redo` and `--fix`), `shipcraft pr` and `shipcraft check` write.
  - The queue file: only `shipmaster item ready`, which moves one entry to the end of Now in the installation queue or a listed file (item 106), and `<file>.orq/queue-edit.lock`.
  - Never: a merge (ADR-009), a move of `main` (spec-05), or any other write to the queue file.
- Running an agent program from a session worktree crosses the same boundary, since shipmaster would treat worktree content as its own tool. Point 6 closes it.

Today:
- No single list exists; the specs name shipmaster's writes in many places.
- The base fetch moves local `main` through a symlinked `refs/remotes/origin` (pr46-fc32c57b9eae-F1).
- A relative program path or PATH entry runs a program from the session worktree (pr10-ab0a0a741908-F1).
- `shipmaster run` takes its run lock through a symlinked `<D>/orq/run.lock` and empties the file it points to (A1-item067).
- `shipmaster run` opens its journal through a symlinked `<G>/orq/journal.jsonl` or `<G>/orq` and creates the file outside the git dir (A2-item067).

Enforced by: item 067 adds the list to spec-04 with the snapshot of criterion 10, and stops shipmaster's `git status` read from writing the index. A write through a symlink is refused before it happens on the base refs (item 061) and on shipmaster's own files under the git dirs and the queue folder (item 068); git's writes through linked ref and reflog folders stay a later item (item 067's Limits, L2). The four breaches are fixed by item 061 (E7), item 058 (E4) and item 068 (A1-item067, A2-item067).

### 4. After a signal, no new step

Rule:
- After SIGINT, SIGTERM or SIGHUP, `shipmaster run` starts no new step and prints no new progress line. Every port call that writes (git, shipcraft, gh, an agent start) returns at once as cancelled instead of running, and the run returns (item 096). A call already running finishes or is stopped, as item 008 says; a git, gh or shipcraft call that may run hooks or tests finishes, and any other is stopped (item 078).
- No commit, push or session starts after the signal, whatever stderr and stdout are (a full pipe included).
- `shipmaster run` exits with 128 + n within 15 s of the signal when sessions run, and within 3 s when no session runs, or right after the SIGKILL at 3 s of a short git, gh or shipcraft call that ignored SIGTERM (item 160). These are the bounds of today's constants (two sessions stopped one after the other, plus three 1 s writes, and the runner's 3 s SIGTERM grace), not a new watchdog.
- `shipmaster queue` keeps its own signal rule (spec-05).

Today: with stderr a full pipe, SIGTERM during `shipcraft red` lets the main thread commit the RED and print `red committed` and `green started` while the watcher (`crates/shipmaster-cli/src/main.rs:184`) waits 1 s on its write (3 of 3 runs; pr13-b858b2475231-F1).

Enforced by: item 055 (E1). A hostile-environment test checks the two bounds and "no commit, push or session after the signal".

### 5. Symlinks

Rule for the base:
- shipmaster refuses a symlink on `refs/remotes`, on `refs/remotes/origin`, or on any part of the base name below it (each folder of `<base>` and the ref file), in the common git dir, wherever it points. It fails closed.
- Under point 3, the same refusal covers `refs/heads` and any part of the base name below it, since the fetch's write of `refs/remotes/origin/<base>` can reach `refs/heads/<base>` through them (item 061).
- The project's fresh items then wait for their base with item 031's existing line for a base that cannot be read, `shipmaster queue: project <p> waits for its base: <e>; nothing fresh starts in <p> until it can be read`, and `main` never moves.

Rule for `<project>.orq`:
- shipmaster follows a symlinked `<main checkout>.orq`. The path shipmaster builds and its resolved path count as the same worktree in every identity check (reuse, removal after a refusal or a merge, the "checked out in" check).
- Lines and refusals print the path shipmaster built, not the resolved one.
- This supports worktrees on another disk while there is no setting for that.

A project path given through a symlink already works, because git returns resolved paths.

Rule for `<file>.orq`:
- shipmaster refuses a symlinked queue folder `<file>.orq`, wherever it points, before any write; only `<main checkout>.orq` is followed (item 068).

Today:
- A symlinked `refs/remotes/origin` lets the base fetch rewrite local `main`, since the guards check only git symbolic refs (`crates/shipmaster-adapter-git/src/lib.rs:730-783`; pr46-fc32c57b9eae-F1).
- A symlinked `<project>.orq` matches no worktree, since paths compare byte for byte, so run 1 leaves its worktree and run 2 refuses it (`crates/shipmaster-core/src/worktree.rs:321`; pr24-8caf67c1f4fc-F1).

Enforced by: item 061 (E7) for the base refusal, item 060 (E6) for `<project>.orq`, and item 068 for `<file>.orq`.

### 6. Spawns and paths: closed outcomes

Rule for spawns:
- A spawn ends in one of two errors, through one shared helper: `Missing` means no file at the path, or none on PATH, as shipmaster looks it up; `Failed` means the file was found but could not start, with the OS error and a hint (for example a missing `#!` interpreter).
- shipmaster resolves the program before the spawn and spawns an absolute path. A relative program path resolves against shipmaster's working directory. A bare name resolves against PATH, skipping relative and empty entries. The child's PATH is not changed.
- `Missing` shows the absolute path shipmaster looked for. A bare name that no PATH entry holds keeps its name, since there is no path to show.
- The helper lands first in the agent runner. git, gh and shipcraft move to it in a later item.

Rule for paths: a path shipmaster is given ends in one of a closed list of outcomes, each with one refusal template:
- missing;
- not a directory;
- not a regular file;
- a symlink where one is refused (point 5);
- not readable;
- not UTF-8 (point 1).

The templates are filled per site, as items touch them; this spec does not freeze their texts.

Today:
- An existing program whose `#!` interpreter is missing is reported as not installed, since every ENOENT becomes `Missing` (`crates/shipmaster-adapter-agent/src/lib.rs:369-372`; pr10-ab0a0a741908-F3).
- A relative program path, or a relative or empty PATH entry, resolves in the session worktree, not shipmaster's working directory (`crates/shipmaster-adapter-agent/src/lib.rs:343-346`; pr10-ab0a0a741908-F1).
- There is no closed list of path outcomes; an ENOTDIR read falls through to a generic "failed" refusal (point 7).

Enforced by: item 058 (E4) in the agent runner. It amends item 005 step 5 and its criterion 13, which say `Missing` carries the path as given. Moving git, gh and shipcraft to the helper is a follow-up item.

### 7. A file given as the project

Rule:
- When the project argument names a regular file, shipmaster gives the not-a-Shipcraft refusal of item 003, as for a missing path or an empty folder: `shipmaster refused: <project> does not use Shipcraft (no .shipcraft.toml)`, exit 1. Shipcraft does not run.
- Other read failures of `.shipcraft.toml` (not readable, a folder, invalid TOML) keep the `.shipcraft.toml failed` refusal.
- This is the site-specific template of point 6's "not a directory" outcome for the project argument of `shipmaster run`: the not-a-Shipcraft refusal fills it until item 056 confirms it (see Open questions).

Today: a regular file as the project gives `.shipcraft.toml failed` with `Next: fix .shipcraft.toml and run again`, because `roles()` maps only NotFound to "no config" (`crates/shipmaster-adapter-shipcraft/src/lib.rs:149`; pr8-ce87472bf484-F3 and pr8-65711026657a-F2, one defect).

Enforced by: item 056 (E2).

### 8. The replay cap counts the journal

Rule:
- In item 020's replay cap refusal, `<k>` is the journal's count: the peak streak of that reason over an uncapped replay of the journal.
- `<k>` does not count the failure of a fix row whose answer has a note, and a noted review row ends the CI failures in a row before it, unless a later fix row with no note has the same head (item 150).
- The trigger does not change: the refusal still fires at the first cap hit, but not in a run that has a note: that run reads the statuses (item 150).
- So the Next line's promise holds: `shipmaster run` again with `--ci-cap` (or `--review-cap`) above `<k>` reads the statuses instead of refusing again.
- Item 020's Behavior step 1, which defines `<k>` as the state machine's `rounds()` count, is amended to match its choice 3 and its Why text.

Today: `<k>` is clamped at the cap, so "run shipmaster run again with --ci-cap above <k>" can lead to a second cap refusal (`crates/shipmaster-core/src/pr.rs:955-979`; pr27-f74be279a81f-F1).

Enforced by: item 062 (E8).

### 9. Which escapes waited on a policy

The brainstorm marked three escapes as needing no policy: the non-UTF-8 panic, the post-checkout hook and the replay cap count. The rechecks marked all three as policy-dependent. With points 1, 2 and 8 decided above, the question is closed: no planned item E1 to E8 still waits on an owner decision. Each still needs its item doc before its RED.

## Acceptance criteria

All criteria use fake `shipcraft`, `gh`, `codex` and `claude` and temporary git repositories, as the 0.1 items do.

1. A non-UTF-8 command word gives the usage line and exit 2. A non-UTF-8 project path, queue file or item id, for `run`, `status`, `queue` and `report`, gives a three-line refusal and exit 1. No case exits 101 or prints `panicked` (item 057).
2. `std::env::args` appears in clippy's `disallowed-methods`, and `cargo clippy --workspace --all-targets --locked -- -D warnings` passes (item 057).
3. A post-checkout hook that exits 1 after `git switch -c`: the refusal's Next line is the after-the-branch line of item 006 choice 17. The same hook with `git worktree add -b`: the Next line names the branch and the worktree that exist (item 059).
4. SIGTERM during `shipcraft red` with stderr a full pipe: 0 commits after the signal, no `red committed` or `green started` line, exit 143 within 3 s. With a fake session running, exit within 15 s and 0 sessions started after the signal (item 055).
5. `refs/remotes/origin` a symlink to `refs/heads`: local `main` is unchanged after the queue's base check, and the project's fresh items wait with the "cannot be read" reason. The same holds with `refs/remotes` itself a symlink (item 061).
6. `<project>.orq` a symlink to another folder: run 1 removes the worktree and branch as it would without the symlink, and run 2 reuses a kept worktree. Every line prints the path under `<project>.orq` (item 060).
7. A relative agent program path names the program under shipmaster's working directory, never the session worktree's. A relative or empty PATH entry is skipped. An existing program with a missing `#!` interpreter gives `Failed`, and a missing one gives `Missing` with the absolute path shipmaster looked for (item 058).
8. A regular file as the project gives `shipmaster refused: <project> does not use Shipcraft (no .shipcraft.toml)`, exit 1, and the fake `shipcraft` never runs (item 056).
9. A journal whose CI peak streak is above the run's CI cap: the replay cap refusal's `<k>` is the peak, and a rerun with `--ci-cap` above `<k>` reads the statuses (item 062).
10. Once the write-set list is in spec-04: a snapshot of refs and folders before and after each binary case of this spec shows no write outside the list (item 067; the three files that write nothing are wrapped after it, item 067's Limits L6).
11. A symlinked `<D>/orq/run.lock`, `<G>/orq/journal.jsonl` or `<queue file>.orq`: shipmaster refuses before the write, and criterion 10's snapshot shows no write outside the list (item 068).

## Out of scope

- Rollback of a git step that failed after its change (point 2, option A).
- A hard exit deadline beyond today's constants (point 4).
- Paths as arbitrary bytes end to end (point 1, option C).
- A setting for where worktrees live (point 5).

## Open questions

- No point of the contract is open. These rules are readings of the accepted defaults where the draft was silent, for the enforcing items to confirm:
  - point 1: the flag-name and flag-value split, and a non-UTF-8 `<item>` refused before spec-04's item-id usage check;
  - point 2: the `git worktree add -b` Next line in the form of item 017's kept line;
  - point 6: a bare name not found on PATH keeps its name in `Missing`;
  - point 7: the draft's default is the not-a-Shipcraft refusal now, and says a new refusal, `<project> is not a directory` with `Next: name the project's folder (the item and the project may be swapped)`, replaces it in the same item once point 6's closed path list is adopted. Point 6 adopts that list, so item 056 confirms which of the two it ships before its RED; this spec keeps the not-a-Shipcraft refusal until then.
- The refusal texts no draft gave (point 1's non-UTF-8 refusal, point 2's `git worktree add -b` Next line, and point 6's path templates) are frozen by the items that enforce them.
