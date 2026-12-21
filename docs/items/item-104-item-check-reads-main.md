# Item 104: A person sees whether the card on main is ready

Lane: behavior
Area: app, card, cli, git, json
Branch: item/104-item-check-reads-main

This is a new behavior, with no line that names a release it fixes. The RED runs `shipcraft red` without `--fix`.

What changes:
- `shipmaster item check <project> <id>` also reads the item file as committed on `main`, through one shared function that a fresh start also uses (`file_at_base`). It says when the file of the checkout differs from the file on `main`, or is not on `main`.
- It reads the item's state the way `shipmaster status` computes it, with the same function (`gather_project`): the journal, the run locks, the worktree and the branches. It says when the item has started, was delivered or was closed, so that it cannot be marked ready.
- It looks whether the anchor of the card's `## Pre-RED gate` record is a commit on `main`, and counts the commits of `main` after it that change a path outside `docs/`. That count is a note, never a block.
- The document `shipmaster-item-check` stays at version 1 and gains keys: `state`, `can_mark_ready`, `blocked_by`, `notes`, `main`, and `anchor_on_main` and `anchor_behind` in `record`. The text view gains one line for each block and each note, and the last line of a complete card says whether it can be marked ready.

Order: after item 103, which is on main. Nothing else comes before it. Item 105 comes next. Item 106 (`item ready`) refuses exactly when `can_mark_ready` is `false`.

Status: draft by Claude, 2026-12-21. The pre-RED gate ran the same day in a scratch clone of main at 7d98561: the RED, then the GREEN, with every case as below. "Run" below means that gate, on macOS only, with real git and no agent, `gh` or `shipcraft` (the command calls none). "Read" means read in the code, not run. The built program was driven on the 133 item files of main, with a copy of a real attempt journal, and on projects in the states of fact 6. Another session reviewed this file and its prototype the same day: it ran the RED of the prototype on main again (the same 1,838 passes and 16 failures), drove the built program on projects in more states (fact 15), and found states where a block said something untrue. It changed the prototype for them in its own clone and ran the gate again for what changed (facts 1, 2, 3, 13 and 15): the texts of `not_on_main` and `differs_from_main`, the fact of a worktree, and an item file that cannot be read is no longer looked for on `main`. Cases 2, 5, 9 and 16 changed; no code, key or case was added or removed. A second review the same day ran the gate's RED and GREEN again and drove the built program on more states (fact 16). With `main` behind `origin/main`, `anchor_not_on_main` told the person to run the pre-RED gate again for an anchor that only had to be pulled; its text now says to pull `main` first, as the other two do (L6). Case 3 changed; no code, key or case was added or removed.
- choice 1: open questions (c), (d) and (l) of ADR-013 are answered as recommended. The orchestrating session took them on 2026-12-21, under Victor's standing delegation for the orq items. A later item can change each of them.
  - (c) An item that was delivered or closed gets the code `item_finished`, from the journal's `merged` or `closed` row that counts (item 133's rule), and the state `started`. So a reader that knows only `started` still sees an item that cannot be marked.
  - (d) The check reads the local `main` today, through the function that a fresh start uses (`file_at_base`), with the same base (`BASE_BRANCH`). The item that builds ADR-015 changes both at once. The two reads of the new port, `has_file` and `commits_after`, build `refs/heads/<base>` in the git adapter themselves, so that item changes them too (L9).
  - (l) Not in this phase. The program does not refuse an adversarial check by the card's author. The rule stays with the sessions, and the record stays a claim.
- choice 2: the state is read by `gather_project`, the function of `shipmaster status`, for a project made from the path, with the item's id. The check still reads no queue file (item 103, choice 1). So it cannot see an item lock, which lives beside a queue file: it passes a port that has none (L1). It sees the run lock, which every run holds in the checkout it works in (fact 9).
- choice 3: an item has started when, in this order, a run holds its run lock or that lock cannot be read, it has a worktree, its branch is checked out, it has an item branch, or the journal has a row of it that is not a draft. Only the first fact is named. A merge or a closing that counts comes first of all, with `item_finished`. Rows of a draft alone (item 050) do not start an item, as in `status`.
- choice 4: "on main" is byte for byte: the blob at `refs/heads/main` equals the bytes of the checkout's file. A checkout file that cannot be read counts as `differs`. A missing file is told apart from a `main` that cannot be read by a second read, `BaseHistory::has_file` (`git ls-tree`), only after `file_at_base` failed. So a fresh start makes the same git call as today. An item file that cannot be read (the gap `unread`) is not looked for on `main`: `main.file` and `main.error` are `null`, and no block of `main` or of the anchor is added. Its path may be `docs/items` (item 103, L2) or a file that is not UTF-8, and a block of `main` would then say something untrue.
- choice 5: the anchor is the checkout's record. When the file differs from `main`, `differs_from_main` blocks anyway.
- choice 6: `blocked_by` lists every block, in a fixed order, and `can_mark_ready` is `true` exactly when it is empty. `not_ready` is one of them, so a reader needs no second rule. The text view leaves `not_ready` out, since the gap lines say it.
- choice 7: `state` is the first that holds of `started`, `missing`, `blocked`, `uncommitted` and `ready`. It is the summary the board shows; `blocked_by` is the detail.
- choice 8: when the file on `main` cannot be read (step 2), there is no `not_on_main`, `differs_from_main` or `anchor_not_on_main`, since none of them is known. When only the anchor cannot be read (step 3), there is no `anchor_not_on_main`, and `main.file` keeps what step 2 read. When the state cannot be read, there is no `item_started` or `item_finished`.
- choice 9: the last line of a card with gaps does not change. A complete card's line gains `, and it can be marked ready` or `, but it cannot be marked ready`.
- choice 10: these keys of the draft of 2026-12-12 stay out: `rev` (the revision, for the first item that takes `--rev`), the card on `main` as an object of its own (`main.ready`), and `args` in each block. Item 103 named `rev` as item 104's; it moves because no command of this item takes it.
- choice 11: no refusal, exit or usage line changes. A project that git cannot read is not a refusal: the check ran, exit 0, with what blocks.

Sources: ADR-013 (sections 1 and 2, the command table, "JSON documents", open questions c, d and l); ADR-015; items 052, 103, 133 and 135; the audit of 2026-12-17 of items 103 and 104; `docs/specs/spec-04-cli.md` and `spec-05-queue-and-limits.md`.

## Discovery card

- Problem:
  - `shipmaster item check` judges the file in the checkout only. A card can show no gap there while `main` has an older file or none, and a fresh start then reads `main`.
  - It says nothing of an item that has started or is done, so a person could mark ready an item that was already delivered. A branch alone does not say it: Shipmaster removes the branch after a merge.
- Success signal:
  - For any item, `shipmaster item check <project> <id>` says whether the card can be marked ready, and, when it cannot, each reason with its code, in text and in JSON.
  - On a project whose item `status` shows as done, running or waiting for a person, the check never says `can_mark_ready: true`, but for a run that holds only its item lock (L1).
- Out of this item:
  - the file's revision and `--rev` (choice 10);
  - writing anything: `item new`, `ready`, `unready`, `set` and `land` (items 105, 106, 113, 112 and 114);
  - the fetched `origin/main` of ADR-015 (choice 1, d);
  - any change of `shipmaster status`, its document or its text view;
  - a queue that waits on the ready card (item 108).
- Process:
  - RED stubs: the port `BaseHistory` in the new file `crates/shipmaster-core/src/on_main.rs`, re-exported from the core's root, and its implementation for `GitCli` that gives `Ok(false)` and `Ok(None)`. Nothing else: no `file_at_base`, no app or CLI change.
  - The RED edits the golden file `shipmaster-item-check.json` and one sentence of the golden folder's README by hand, and commits them with the tests, the stubs and the lock.
  - The GREEN makes one commit and stops above 735 measured product lines.

## Measured for this item

1. Run: at the RED commit, the whole workspace had 1,838 passes and 16 failures (see fact 14 for the last change of case 5 and 7): the 13 new cases and the three cases of item 103 changed in place (item 103's cases 4, 5 and 9, here 14, 15 and 16), each on its own assertion (no `state` key, the old last line, the stub's `Ok(false)` and `Ok(None)`, `.file_at(` read outside `on_main.rs`). The review ran the whole workspace at the RED commit again: the same 1,838 passes and 16 failures. With the review's cases 2, 5, 9 and 16, and the second review's case 3 (fact 16), `item_check.rs` and `item_check_main.rs` still fail at RED on the same 13 cases.
2. Run: at the GREEN commit, the whole workspace passed (1,854 tests); with the review's changes too (fact 15). The test files and the golden file at the GREEN commit are those of the RED commit, byte for byte. `cargo fmt --check` and clippy with `-D warnings` passed at both commits. With this file in place of item 104's, the 99 tests of the item-files adapter passed, and the built program gave it the one gap `adversarial`, with `item_started` (the checkout was on this item's branch) and `differs_from_main`.
3. Run: against main at 7d98561, the RED and the GREEN together add 448 product lines and remove 11 (`git diff --numstat` over `crates/*/src`), the review's changes included; the RED's stubs are 28 of the added lines before the GREEN replaced them. At the factor 1.36 that is 609 expected lines (fact 13).
4. Read: a fresh start reads the item file at `main` in two places, `start_spec` (`card.rs`) and `start_areas` (`lock_areas.rs`), each with `BranchFiles::file_at(base, path)` and `BASE_BRANCH` from the app. `start_areas` also reads the item's own branch when it exists; that read is not a read of `main` and stays `file_at`.
5. Read: `BranchFiles::file_at` gives the same `ToolError::Failed { what: "git cat-file", .. }` for a missing file, a missing branch, a blob that is not UTF-8 and a git that fails. So a missing file needs a second read. `VcsHistory::contains` takes only a full id and tests `HEAD`, so the anchor needs its own read.
6. Run, with the GREEN, by the built program (each line one call, exit 0, nothing on stderr):
   - a complete card committed on `main`: `..., and it can be marked ready`;
   - a card only in the checkout: `not_on_main`; one line more in the checkout: `differs_from_main`;
   - a checkout on a branch that does not have the file, while `main` has it: item 103's refusal `item_file_missing`, exit 1 (unchanged);
   - an item branch: `item 903 has started: branch item/903-c exists`; a worktree in the folder `status` builds: `git lists its worktree <path>`, also once its folder is gone; a journal `start` row: `the journal has its attempts`; a `merged` row: `item 906 is done: the journal has its merge`; a `closed` row: `... has its closing`;
   - one code commit after the anchor: the note `main has 1 commit after the anchor ...`, and the card can be marked;
   - `core.autocrlf` on, the file checked out again with CRLF line ends: `git status` calls it clean, the check says `differs_from_main` (L3);
   - a linked worktree given as the project: `state_unknown` with `... is a linked worktree of ...; list the main checkout in the queue file`, and `main` read (L2);
   - an item file that is a link to a file outside the project: `file` is the absolute target and `main_unread` with `git ls-tree failed: path "..." is not inside the project` (L5);
   - a folder that is not a checkout: `state_unknown` (`git rev-parse failed: ... is not the top folder of a git checkout: ...`) and `main_unread` (`git ls-tree failed: exit 128: fatal: not a git repository ...`);
   - `main` renamed: `main_unread` with `git ls-tree failed: exit 128: fatal: Not a valid object name refs/heads/main`, and the state read;
   - no git on `PATH`: `state_unknown` and `main_unread`, each with `git is not installed or not on PATH`;
   - `SHIPMASTER_SESSION=1`: the same output.
7. Run, with the GREEN, on the 133 item files of main in the clone, with a copy of a real attempt journal in its `.git/orq`: every call exited 0, in text and JSON, with nothing on stderr; 266 calls took 39.9 s in a debug build. The checkout was on the item branch of this item. All 133 files were `same` on `main`. 108 items were `started` with `item_finished` first (the journal's merge or closing), item 104 was `started` with `its branch is checked out`, and the 24 others were `missing` with `not_ready`. None could be marked ready. Two records have an anchor (items 102 and 103); both anchors were read on `main`.
8. Run: `git ls-tree -z --full-tree refs/heads/main -- <path>` prints nothing and exits 0 for a path that is not there, and exits 128 when the branch is not there. `git rev-list --count <anchor>..refs/heads/main -- ':(top)' ':(top,exclude)docs'` counts a commit that changes `docs/` and another path, and not one that changes `docs/` only. git 2.54.
9. Read: `read_project` in `crates/shipmaster-core/src/status.rs` reads the run lock in the main checkout's git folder and in each item worktree's, the journal of the common git folder, the worktree list and the item branches. It fails, with the project's `problem`, when the path is not the top folder of a git checkout or is a linked worktree. Its text for a folder that is not a checkout is `git rev-parse failed: <path> is not the top folder of a git checkout: <git's line>`, with no `exit 128`.
10. Read: `ToolError::Missing { program: "git" }` is written `git is not installed or not on PATH` by `tool` in `status.rs`, and `ToolError::Failed { what, detail }` is written `<what> failed: <detail>`. The check uses `tool` for every git error it shows.
11. Run: the CLI cases of item 103 run the program with `PATH` set to an empty folder, so no git. With the GREEN they take the path of fact 10, exit 0 with nothing on stderr, and the golden file holds `git is not installed or not on PATH` twice.
12. Run: the snapshot of the whole case folder (`.git`, the worktree and the journal included) is the same before and after 24 calls, in text and JSON, outside and inside both session variables. Nothing writes the index or a ref.
13. Run: product lines against main, by file, the review's changes included: the core 247 (`ready_mark.rs` 210, `on_main.rs` 27, `lib.rs` 4, `lock_areas.rs` 5, `card.rs` 1), the git adapter 80, the app 121 (`item.rs` 101, `json.rs` 20). Tests: 979 lines in three new files, 47 added and 3 removed in `item_check.rs`, 24 lines of the golden file and one of its README. Docs: 7 changed lines in four files.
14. Run: after the whole-workspace runs of facts 1 and 2, cases 5 and 7 gained the steps of a held run lock, a run lock that cannot be read (a folder in its place) and a checkout on the item's branch, and the spec's text on the lock was corrected. At both commits again: `item_check_main.rs` (10 failures at RED, 10 passes at GREEN), the other case files of this item at GREEN, `cargo fmt --check` and clippy with `-D warnings`. In case 7, the held run lock of item 906 holds the whole project (its holder line names no areas), so `status` shows 901 as `waits` for its area: the case compares the check with the states that mean the item itself has begun (`running`, `done`, `waits_for_person`).
15. Run, by the review, with the built program of the gate and then with its changes:
   - `shipmaster status`, `status --json`, `pending`, `pending --json`, `report` and `report --json` on a project with a branch, a merge row and a gated queue: the same bytes as main's; `item check`'s refusals and usage lines: the same bytes and exits as main's;
   - a checkout on a branch made before a PR changed the card on `main`: `differs_from_main`. The gate's text told the person to land the change by a PR, while `main` had the newer file. A `main` behind `origin/main`, with the card merged there: `not_on_main`, whose text told the person to land a file that a PR had already landed. Both texts now say to pull `main` first;
   - an item worktree whose folder was deleted (git lists it as prunable, `status` says it waits for a person): the gate's text said `its worktree <path> exists`; it now says `git lists its worktree <path>`;
   - a `docs/items` that cannot be listed gave `not_on_main` for `docs/items`, and an item file that is not UTF-8, committed on `main` with the same bytes, gave `main_unread` with `git cat-file failed: ... is not UTF-8`. Neither file is looked for on `main` now (choice 4);
   - a detached HEAD at `main`, a draft row alone, a journal with a line it cannot read (`state_unknown` with `status`'s text), a clone with no local `main` (`main_unread`), a repository with no commit (`main_unread`), and a waiting item with a `start` row: each as the tables below say;
   - 15 calls in text and JSON, outside and inside `SHIPMASTER_SESSION`, on five items: no file under the case folder changed (`stat` of every path, before and after);
   - with the changes: the whole workspace passed at GREEN, `cargo fmt --check` and clippy with `-D warnings` passed.
16. Run, by the second review, in its own clone of the prototype:
   - the whole workspace at the RED commit: 1,838 passes and 16 failures, the 16 cases of this item, each on its own assertion; at the GREEN commit: 1,854 passes. `cargo fmt --check` and clippy with `-D warnings` passed at both. No test or golden file differs between the two commits. Product lines against main: 448 added, 11 removed;
   - `status`, `status --json`, `pending`, `pending --json` and `report` on six projects (ready, a branch, a worktree, a refused end, a closing, a draft card with a branch): the same bytes as the RED build, which is main and the stubs, but for the path of the program in `pending`'s commands. `item check`'s usage line and refusals: the same bytes and exits;
   - the states of fact 6 and fact 15, and a card staged only, a held run lock in the main checkout's git folder, an item file on `main` that is not UTF-8 (`main_unread`, `git cat-file failed: ... is not UTF-8`), a merge with its worktree still there (`item_finished`), and a draft row alone (the card can be marked): each as the tables say. 34 calls in text and JSON, each also inside `SHIPMASTER_SESSION` and `ORQ_SESSION`: the same output, and no file under the case folders changed;
   - a `main` behind `origin/main`, with the card and the commit of its anchor only on `origin/main`: `not_on_main` (or `differs_from_main`) and `anchor_not_on_main`, whose text told the person to run the pre-RED gate again. Once `main` was moved to `origin/main`, the card could be marked ready with the same record, so the gate did not need to run again. The text now says to pull `main` first. With that change: case 3 fails at RED on its own assertion with the other nine cases of `item_check_main.rs`; at GREEN, `item_check_main.rs`, `item_check.rs`, `status_ready.rs`, `json_snapshots.rs`, `json_names.rs`, the core, the git adapter and the arch tests pass; `cargo fmt --check` and clippy with `-D warnings` pass; product lines stay 448 added and 11 removed.

## Behavior

### What the check reads

`shipmaster item check <project> <id> [--json]` keeps every argument, refusal, exit and usage line of item 103. After it has loaded and judged the file of the checkout:
1. The item's state: `gather_project` for a project with the canonical path, a name `""`, and the id, with the git, journal and item-file adapters, and an item-lock port that has no lock. A `problem` of that project is `state_unknown`. Else the item of that id, when there is one, is read as choice 3 says.
2. The file on `main`, only when the item file was read (choice 4): `file_at_base(&git, BASE_BRANCH, <file>)`. When it reads, `main.file` is `same` or `differs` (choice 4). When it fails, `has_file(BASE_BRANCH, <file>)`: `false` gives `missing`, `true` gives the error of the first read, and an error gives its own error. Either error is `main_unread`.
3. The anchor, only when the checkout's record has one and step 2 did not fail: `commits_after(BASE_BRANCH, <anchor>)`. `Some(n)` is on `main`, with the note when `n > 0`. `None` is `anchor_not_on_main`. An error is `main_unread`, unless step 2 already gave one.

It still writes nothing, reads no queue file and calls no `gh`, `shipcraft` or agent. It holds a run lock only as a shared lock for one read, as `shipmaster status` does (item 035). It runs inside an agent session with the same output.

### The blocks

In this order, each at most once. `<base>` is `main`, `<file>` the file as item 103 names it, `<n>` a number.

| Code | When | Text |
|---|---|---|
| `state_unknown` | the state cannot be read | `shipmaster cannot tell whether item <id> has started: <problem>` |
| `item_finished` | a merge counts | `item <id> is done: the journal has its merge` |
| `item_finished` | a closing counts | `item <id> is done: the journal has its closing` |
| `item_started` | choice 3 | `item <id> has started: <fact>` |
| `not_ready` | the card has gaps | `the card has 1 gap`, `the card has <n> gaps` |
| `main_unread` | step 2 or 3 failed | `<base> cannot be read: <error>` |
| `not_on_main` | no such file on `main` | `<file> is not on <base>; pull <base> first, and if it is still not there, land it by a PR, then check again` |
| `differs_from_main` | other bytes on `main` | `<file> differs from the file on <base>; pull <base> first, then land this file by a PR or take the file from <base>, and check again` |
| `anchor_not_on_main` | the anchor is no commit on `main` | `the anchor <anchor> is not a commit on <base>; pull <base> first, and if it is still not there, run the pre-RED gate again from <base>` |

`<fact>` is the first of: `a shipmaster run holds it`, `its run lock cannot be read`, `git lists its worktree <path>` (its folder may be gone), `its branch is checked out`, `branch <name> exists`, `the journal has its attempts`. `<path>` is the worktree folder as `status` builds it, `<name>` the first item branch in git's order. `<error>` is `tool`'s line (fact 10).

The note, never a block:

| Code | Text |
|---|---|
| `anchor_behind` | `<base> has 1 commit after the anchor <anchor> that change files outside docs/; run the pre-RED gate again if they touch this item`, or `<n> commits` |

### The state

The first that holds: `started` (`item_finished` or `item_started`), `missing` (`not_ready`), `blocked` (`state_unknown`, `main_unread` or `anchor_not_on_main`), `uncommitted` (`not_on_main` or `differs_from_main`), `ready` (no block).

### The text view

On stdout: the gap lines of item 103; then `blocked: <code>: <text>` for each block but `not_ready`; then `note: <code>: <text>` for each note; then the last line:
- with gaps, as item 103: `shipmaster item check: item <id> is not ready: <n> gaps in <file>`, or `1 gap`;
- with no gap and no block: `shipmaster item check: item <id> has every part of the ready card in <file>, and it can be marked ready`;
- with no gap and a block: `shipmaster item check: item <id> has every part of the ready card in <file>, but it cannot be marked ready`.

### Docs (the GREEN's edits)

- `docs/specs/spec-04-cli.md`, the bullet of `shipmaster item check`, which then names items 102, 103 and 104: it reads git and the journal (no item lock, no queue file), and holds a run lock only as a shared lock for one read, as `status` does, the new keys, the `blocked:` and `note:` lines and the two endings of the last line.
- `docs/specs/spec-05-queue-and-limits.md`, "The ready card": the check looks whether the anchor is on `main` and counts the commits after it outside `docs/`; a card can be marked ready only when the same file is on the `main` a fresh start reads and the item has not started, been delivered or closed (item 104).
- `README.md`: the line of `shipmaster item check` says that it also says whether the card can be marked ready.
- `docs/adr/adr-013.md`: the line "Implementation at main" names item 104 as built and items 105 to 107 as files with a title only; open questions (c), (d) and (l) each end with "Answered as recommended on 2026-12-21 by the orchestrating session, under Victor's standing delegation for the orq items (item 104); a later item can change it."
- The golden folder's README is the RED's (Process).

## Frozen interface

The command line, its texts, its exits and the document are frozen. So are the Rust names that the tests call or look for:

```rust
// crates/shipmaster-core/src/on_main.rs (new), re-exported from shipmaster_core's root
/// Port (item 104): what `shipmaster item check` reads of the history of the base a fresh
/// start reads. Never gains a required method.
pub trait BaseHistory {
    /// Whether the tree of `refs/heads/<base>` has a file (a blob) at `path`, relative to the
    /// project's top folder. `Err` when that branch or the repository cannot be read, or when
    /// `path` is not inside the project.
    fn has_file(&self, base: &str, path: &str) -> Result<bool, ToolError>;
    /// `Ok(None)` when `anchor` (7 to 64 hex digits) names no commit that `refs/heads/<base>`
    /// contains; else the number of commits of `base` after it that change a path outside
    /// `docs/`.
    fn commits_after(&self, base: &str, anchor: &str) -> Result<Option<u32>, ToolError>;
}
/// The GREEN adds it to the same file: the one read of a file at the base a fresh start
/// reads, for `start_spec`, `start_areas` and `item check`.
pub fn file_at_base(files: &dyn BranchFiles, base: &str, path: &str) -> Result<String, ToolError>;
// shipmaster_adapter_git: impl shipmaster_core::BaseHistory for GitCli
```

`GitCli`'s errors, which the adapter cases check:
- `has_file`: `what` `git ls-tree`. A path that is empty, absolute, or has a `.` or `..` part gives `path "<path escaped>" is not inside the project` before git runs, as `file_at` does. A missing branch gives `exit 128: ...`.
- `commits_after`: an anchor that is not 7 to 64 hex digits is `Ok(None)` before git runs, so no argument starts with `-`. One that names no commit is `Ok(None)`. A known commit with a missing branch gives `what` `git merge-base` and `exit 128: ...`.

The document `shipmaster-item-check`, version 1, gains these keys; no key changes type or meaning, so the version stays 1 (golden rules, below):

| Key | Type | Meaning |
|---|---|---|
| `state` | string | choice 7 |
| `can_mark_ready` | boolean | `blocked_by` is empty |
| `blocked_by` | array | `{"code", "text"}`, the blocks in their order |
| `notes` | array | `{"code", "text"}`; today only `anchor_behind` |
| `main` | object | `base`: the base a fresh start reads (`"main"` today); `file`: `"same"`, `"differs"`, `"missing"`, or `null` when step 2 failed or the item file cannot be read; `error`: the error line of step 2 or 3, or `null` |
| `record.anchor_on_main` | boolean or null | `null` without an anchor, when the item file cannot be read, or when `main` cannot be read |
| `record.anchor_behind` | integer or null | set only when `anchor_on_main` is `true` |

`text` keeps its meaning, the last line of the text view; its value changes only for a complete card (choice 9).

Facts that keep the RED right:
- Names that exist only after the RED's stubs: `BaseHistory` and its `GitCli` implementation. `file_at_base` exists only after the GREEN: case 13 reads the sources and fails until then. `MarkBlock`, `ReadyMark` and the rest behind the command line are the GREEN's choice; no test calls them.
- No refusal of this item comes from a port. Where a port's `ToolError::Failed { what, detail }` is shown, the text is `what`, then ` failed: `, then `detail` (`tool` in `status.rs`, fact 10). A folder that is not a checkout gives `git rev-parse failed: <path> is not the top folder of a git checkout: ...` (fact 9), so a case asserts the prefix `git rev-parse failed: ` there, and `git ls-tree failed: exit 128: ` for `main`; git's own words differ between versions.
- No text of this item goes through `pending_shell_quote`: none names a command to type with a path. Paths are printed as they are; the folder of `Case` holds a space (`project with spaces`).
- The CLI cases build their fixtures with `crates/shipmaster-cli/tests/fixtures/run_support.rs` (`#[path = "fixtures/run_support.rs"] mod support;` and `include!("fixtures/me.rs")` for `me!()` and `json_name!()`). `Case::init` makes a repository on `main` with `GIT_*` removed, hooks off and no automatic maintenance; `clean_command` sets `HOME` and `GIT_CEILING_DIRECTORIES` to the case's root and refuses a working folder that is not strictly inside it, so the program runs from `c.home`. The cases put in `bin` a `git` that runs the real one and fakes of `shipcraft`, `gh`, `codex` and `claude` that write a `ran` file and exit 97, and set `PATH` to `bin` alone. The journal is written by hand to `<project>/.git/orq/journal.jsonl` (that folder keeps its `orq` name), one JSON row a line, in the shapes of `status_closed.rs`: `start`, `end`, `merged` and `closed` rows. An item worktree is `git worktree add` at `<root>/project with spaces.orq/item-<id>`, the folder `status` builds. A held run lock is `<git folder>/orq/run.lock` in the worktree's git folder (`git rev-parse --absolute-git-dir` run there), with a holder line such as `{"pid": 1, "item": "901", "since": "2026-12-10T10:00:00.000Z"}`, kept locked by the case with `File::try_lock` (the probe of `shipmaster-adapter-journal` takes a shared lock and sees it held).
- The adapter cases of `base_history.rs` use the git adapter's own `crates/shipmaster-adapter-git/tests/fixtures/run_support.rs` (`#[path = "fixtures/run_support.rs"] mod support;`), with `Case::new`, `init`, `write` and `git`, and `GitCli::new(&c.project)`.
- The golden rules (`crates/shipmaster-cli/tests/fixtures/json-v1/README.md`): a v1 document only gains keys; only a behavior item's RED edits a golden file, by hand, and the GREEN never does. The RED adds the new keys to `shipmaster-item-check.json` and nothing else (`serde_json`'s pretty form, sorted keys, a line end at the end). The input of case 4 does not change: a folder that is not a checkout, with no git on `PATH`, so the golden holds `"state": "missing"`, `"can_mark_ready": false`, `"blocked_by"` with `state_unknown`, `not_ready` (`the card has 11 gaps`) and `main_unread`, each with `git is not installed or not on PATH`, `"notes": []`, `"main": {"base": "main", "error": "git is not installed or not on PATH", "file": null}`, and `null` for both anchor keys. The README's sentence on that file ends: "a draft card with eleven gaps (item 103), in a folder that is not a git checkout and with no git on PATH, so that what blocks the mark is the same on every machine (item 104)."
- `start_areas.rs` and `card_refusal.rs` of the core compare the calls of their fakes, with the base `trunk` too. So `file_at_base` takes the base as an argument and calls `file_at` once, in the same order.
- `item_check.rs`'s `command()` sets `PATH` to an empty folder: its cases see no git (fact 11). Case 5 checks the exact list of keys, the record and the whole stdout; case 9 builds the text view from the golden file.

Unchanged: every refusal, exit and usage line of `item check`; `shipmaster status`, its document and its text; item 052's gate; item 102's and 103's codes, texts and order; what a fresh start reads.

## Acceptance criteria (countable)

The cases are 1 to 16, in the order of the files. Cases 14, 15 and 16 are locked cases of item 103 changed in place. The others are new.

In `crates/shipmaster-cli/tests/item_check_main.rs` (new). Each case is a repository on `main` with a code commit and item 901's complete card anchored there (`F::new`):

1. `a_ready_card_on_main_can_be_marked_ready`: after a docs-only commit: the 18 keys, `ready`, no block or note, `main` same, `anchor_on_main` true and `anchor_behind` 0, and a text view of the one last line.
2. `a_card_that_is_not_on_main_or_differs_there_is_uncommitted`: a card untracked, then staged, then committed on a checked-out branch only: `not_on_main`; one byte more in the checkout: `differs_from_main`, `main.file` `differs`; that change committed: `ready` again; an item file that is not UTF-8, committed on `main`: only `not_ready`, and `main` with `file` and `error` `null`.
3. `an_anchor_that_main_does_not_contain_blocks_the_mark`: an anchor on a side branch and `deadbee`: `anchor_not_on_main`, `blocked`, `anchor_on_main` false; a card with no anchor: only `not_ready`, both anchor keys `null`.
4. `commits_on_main_after_the_anchor_outside_docs_are_a_note`: one code commit and one docs commit: the note with `1 commit`, still `ready`, and its text-view line; a commit of docs and code: `2 commits`.
5. `a_started_item_cannot_be_marked_ready`: journal rows, then none, then a branch, the checkout on that branch, a worktree, a held run lock in the worktree's git folder, a folder in place of that lock, and the worktree's folder deleted, each with its fact; a draft card with a journal row: `item_started` before `not_ready`.
6. `a_delivered_or_closed_item_is_done_and_cannot_be_marked_ready`: a merge, a closing, a merge followed by an attempt (`item_started`), a merge with its worktree still there.
7. `an_item_that_status_shows_as_started_or_done_cannot_be_marked`: six items in a queue file (merged, refused, a branch, closed, a held run lock, and one fresh); `can_mark_ready` is `false` exactly for those that `status` shows as `running`, `done` or `waits_for_person`, and the first block of each.
8. `a_project_that_git_cannot_read_blocks_the_mark_with_the_reason`: a folder that is not a checkout, no git on `PATH` (exact texts and the text view), and a repository with no branch `main` (`main_unread` only).
9. `the_text_view_names_what_blocks_and_what_to_note`: a complete card that differs, with a note; a card with gaps that has started.
10. `it_reads_git_and_the_journal_inside_a_session_and_writes_nothing`: four items in four states, in text and JSON, outside and inside each session variable: same stdout, and the whole folder unchanged.

In `crates/shipmaster-adapter-git/tests/base_history.rs` (new):

11. `has_file_reads_the_tree_of_a_local_branch`: a file on `main` and on a topic branch; not on `main`: one only on the topic branch, a staged one, an untracked one, a folder, a missing one; a missing branch; five paths refused before git; the repository unchanged.
12. `commits_after_counts_the_commits_of_the_base_after_an_anchor_outside_docs`: 7, 12 and 40 digits at the tip; docs-only commits not counted, docs and code counted; another base; a side commit, `deadbee` and ten zeros give `None`; eight forms that are not an id give `None`; a missing base gives `git merge-base`; the repository unchanged.

In `crates/shipmaster-core/tests/base_read_sites.rs` (new):

13. `one_function_reads_an_item_file_at_the_base`: in the core's sources, `.file_at(` appears only in `on_main.rs`, but for the read of the item's own branch (`.file_at(&branch, `); `on_main.rs` has `pub fn file_at_base(`; `card.rs` and `lock_areas.rs` call `file_at_base(`; the app's `item.rs` calls it and not `.file_at(`.

In `crates/shipmaster-cli/tests/item_check.rs` (item 103's, changed in place):

14. `the_json_document_matches_its_golden_file`: its golden file gains the keys (above).
15. `a_complete_card_has_no_gap_and_every_part_is_met`: the 18 keys; the record with both anchor keys `null`; `state` `blocked`, the two blocks with `git is not installed or not on PATH`, `notes` `[]`, `main`; the last line `..., but it cannot be marked ready`; the text view with the two `blocked:` lines.
16. `the_text_view_lists_each_gap_with_its_owner_then_one_line`: the `blocked:` lines of the golden file but `not_ready`, before the last line; for item 903, whose file cannot be read, only the line of `state_unknown` (choice 4).

### Locked cases

The gate ran the whole workspace at RED and at GREEN (facts 1 and 2). Only cases 14, 15 and 16 of the older files changed, each in place. Near this item, and as they are: item 103's other cases in `item_check.rs` and `status_ready.rs`, `json_snapshots.rs` and `json_names.rs`; `card_refusal.rs` and `start_areas.rs` of the core (fresh start, through `file_at_base`); `branch_files.rs` of the git adapter; `status_merged.rs`, `status_closed.rs` and `status_held_locks.rs` of the CLI; the arch tests.

| Boundary | Cases |
|---|---|
| Ready, and each of its keys | 1, 15 |
| Not on `main`, staged, on another branch, differs; a file that cannot be read | 2, 9, 16 |
| The anchor: not on `main`, unknown, missing, behind | 3, 4, 12 |
| Started: journal, branch, worktree (also with its folder gone); and before `not_ready` | 5, 7, 9 |
| Done: merge, closing, a merge that no longer counts | 6, 7 |
| `status` and the check agree | 7 |
| git cannot read: no checkout, no git, no `main` | 8, 15 |
| The text view | 1, 4, 8, 9, 15, 16 |
| Inside a session, nothing written | 10 |
| The git port | 11, 12 |
| One function reads `main` | 13 |
| The golden file | 14 |

## Limits and open points for later items (not tested here)

- L1: no item lock. A run that a queue starts holds its item lock before its run lock, which it takes in the item's worktree once it has made it; until then the check says the item has not started, while `status` says `running` (the exception in the Success signal). The check reads no queue file (item 103, choice 1), so it cannot see the lock. `item ready` (item 106) reads the queue file and should refuse on the queue's state too.
- L2: a linked worktree given as the project gives `state_unknown` with `status`'s text, which speaks of the queue file; the file on `main` is still read (fact 6). A folder inside a checkout is not a checkout for the git adapter, which sets `GIT_CEILING_DIRECTORIES` to the project's parent: `state_unknown` and `main_unread`, as for a folder that is not a checkout (run).
- L3: byte for byte means that a checkout with `core.autocrlf` or a `.gitattributes` filter shows `differs` for a file that git calls clean (fact 6). Land the card from a checkout without such a filter.
- L4: the anchor is the checkout's (choice 5). When the file differs, a block already says so.
- L5: an item file that is a link to a file outside the project has an absolute `file`, so `main` cannot be read for it (`main_unread`, `path ... is not inside the project`). A link inside the project is read at its target's path on `main`, as a fresh start reads it.
- L6: `main` is the local branch. Until ADR-015 is built, a `main` that is behind `origin/main` can show `not_on_main` or `differs_from_main` for a card that a PR already merged, and `anchor_not_on_main` for an anchor that is on `origin/main` only; so all three texts say to pull `main` first. The check does not fetch and does not compare `main` with `origin/main`.
- L7: the check reads the whole journal and every worktree of the project, as `status` does. On the 133 items of this repository with a real journal, one call took about 0.15 s in a debug build (fact 7).
- L8: the texts print paths and git's lines as they are. A line end in them is not folded.
- L9: `has_file` and `commits_after` build `refs/heads/<base>` in the git adapter. The item that builds ADR-015 changes them with `file_at_base`. Case 13 allows `.file_at(` outside `on_main.rs` only in the spelling `.file_at(&branch, ` (the item's own branch in `start_areas`); the GREEN keeps that spelling.
- L10: a card that is on `main` but not in the checkout (a checkout on an older branch) is still refused with item 103's `item_file_missing`, exit 1 (fact 6). The check starts from the checkout's file.
- L11: a merge that counts with the item's worktree still there gives `item_finished` (`is done`), while `status` shows the item as waiting for a person (case 6). Both block the mark.

## Pre-RED gate

- Anchor: 7d98561
- Result: passed
- Cases: 16
- Product lines: 448

## Expected size

16 cases: 13 new and 3 changed in place. The cap is 24. At RED, 16 fail.

Product lines, measured against main at 7d98561, without tests and docs: 448 added and 11 removed (fact 13). At the factor 1.36 that is 609 expected lines. Tests: 979 lines in three new files, 47 added and 3 removed in `item_check.rs`, 24 lines of the golden file and one changed line of its README. Docs: 7 changed lines in four files.

The item needs no split. The GREEN stops above 735 measured product lines (ADR-013, decision (a) of 2026-12-18). Then the anchor becomes an item of its own: cases 3, 4 and 12 move there with `commits_after`, `anchor_on_main`, `anchor_behind`, `notes` and `anchor_not_on_main`, and this item keeps the file on `main` and the state (cases 1, 2, 5 to 11, 13 to 16, with the anchor keys `null`).

## For the desktop app

> Changed: `shipmaster-item-check` v1 gains `state` (`started`, `missing`, `blocked`, `uncommitted`, `ready`; show an unknown value as `blocked`), `can_mark_ready`, `blocked_by` and `notes` (each `{"code", "text"}`; show an unknown code by its `text`), `main` (`{"base", "file", "error"}`, `file` being `same`, `differs`, `missing` or `null`; `null` also when the item file cannot be read), and `record.anchor_on_main` and `record.anchor_behind`. Offer "mark ready" only when `can_mark_ready` is `true`. A done item is `state: started` with the code `item_finished`. The check reads git and the journal of the project, but no queue file, so a run that holds only its item lock is not seen (L1). `text` changes only for a complete card: it now ends `, and it can be marked ready` or `, but it cannot be marked ready`. `shipmaster-status` does not change. These differ from the draft of 2026-12-12: no `rev`, no `main.ready`, no `args` in a block, `not_committed` is `not_on_main` and tells to land the file by a PR, `anchor_unknown` is `anchor_not_on_main`, `git_unreadable` is `main_unread` or `state_unknown`, and `item_finished` is new.
