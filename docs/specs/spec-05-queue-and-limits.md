# Spec: queue, limits and area lock (0.2)

Tags: spec, v0.2

## Behavior

### The queue file

- The queue is one TOML file that a person writes and keeps outside every project and outside every `<project>.orq` folder. It names the projects (name and path, with an optional per-project work-in-progress limit), the limits, the run flags the queue passes on, and three ordered lists: Now, Next and Later. Each entry is `<project> <item id>`. shipmaster reads the file and writes it only on `shipmaster item ready`, which moves one entry to the end of Now and keeps every other byte (item 106). shipmaster gives no session its path. The installation queue (item 153) is such a file at a fixed place, `queue/queue.toml` in Shipmaster's data folder, so a session can work out its path; inside an agent session, a command given no file never reads it. The path given to a command may be relative, also from inside a project. A path with a name inside a project or its .orq folder is refused, also when it leaves that folder again with ..; item 140 gives the rule and its limits.
- The limits and their bounds are checked whenever the file is read. A value outside its bound is refused in three lines, so "one or two teams" (BDR-001 BR-1) holds whatever the file says.
  - Work in progress per project: default 2, from 1 to 2.
  - Work in progress overall: default 2, from 1 to 4.
  - Local agent sessions at once: default 2, from 1 to 2.
  - Runner slots, that is `shipcraft pr` calls at once: default 1, from 1 to 2.
- The only run flags the file can pass are `--pack`, `--draft`, `--ci-cap`, `--review-cap`, `--merge-wait` and `--notify`. Each child checks their values with its own usage rules (item 020). `shipmaster queue` also checks `--notify` at its start and runs it for each new wait (item 070). The reader also checks `--merge-wait`'s value with `shipmaster run`'s rule before any child starts, so a bad one makes the file invalid (item 072).
- Item 050: a `--draft` run under the queue holds a session slot for its draft only when a second slot is free for the RED, and never waits for one.
- shipmaster keeps its locks and logs for the file in a folder next to it, `<file>.orq/`. Item 164: once `shipmaster queue import` began on the file (its marks are the tombstone `<file>.orq`, a regular file, or the marker `<file>.orq/imported` or `<file>.orq.imported/imported`), every command refuses the file with `queue_file_imported`, and a project's queue lock whose text names a file with a tombstone has no children to wait for.
- Item 142: `shipmaster queue` adds the file's canonical path to the person's list, `$HOME/.shipmaster/queues`, one absolute path for each line; nothing else writes it. `shipmaster status`, `shipmaster pending` and `shipmaster wait` with no file and no installation queue (item 153) read it and use the one usable file that names the project of the working directory. No session gets a path from it: inside an agent session they never read the list. The list is as safe as the queue file (item 142, L1): a process that can write the home folder can change both, and a file one of whose projects holds the list is neither recorded nor used. While the right file cannot be used, another listed file of the same project is shown instead, with no notice; each command names the file it read.
- Item 119: a project's table may set `key`, the short name shown before its item ids, for example `key = "SM"` gives item 099 the label `SM-099`. It is 1 to 8 of A to Z and 0 to 9, starting with a letter; a project with no `key` has its name in upper case. Any other value is refused in three lines (`projects.<name>.key must be a string`, or that it `is not 1 to 8 of A to Z and 0 to 9, starting with a letter`), and so are two projects with one key. The key is a label only: queue entries, the journal, locks, branches and logs still name the project and the id.

### Areas

- An item names its areas with an `Area:` line in its item file, for example `Area: journal, cli`. shipmaster reads that line the way it reads `Lane:`: it trims and lowercases the names and drops duplicates.
- An item with no `Area:` line, or an empty one, holds the whole project.
- An item's areas are frozen when its run starts: the run records them in its item lock, and each resume records them again from the item file. A `--worktree` run whose worktree does not exist yet reads that file at the commit item 017 starts the worktree from: the item's branch when it exists, else `main`. When the item's branch is checked out in the project itself, the run reads the project's file (item 035). After that, an edit of the `Area:` line does not change what a running item holds. An item in progress with no recorded areas holds the whole project. That covers a run started by hand without `--queue` and the old layout, where the item's branch is checked out in the project checkout itself.
- The queue does not start an item that shares an area with an item in progress in the same project.

### In progress, done, and waiting for a person

- An item is in progress while any of these facts holds:
  - its worktree `<main checkout>.orq/item-<id>` is listed by `git worktree list`;
  - its item lock is held;
  - its branch is checked out in the project checkout (the old layout);
  - a child that this queue started for it still runs.
- Work in progress counts every item in progress, including an item in the merge wait and an item that stopped for a person while keeping its worktree.
- The queue never starts an item whose branch exists but which has no worktree. That covers a merged item and a branch left by a failed add. The status view names the reason.
- An item whose `merged` row (item 065), or `closed` row (item 133), comes after every other non-draft row of it, and which has no worktree and is not in the old layout, is done whether or not its branch exists and whatever its last attempt row's result (items 065 and 133). A counting `merged` row wins over a counting `closed` row, and among `closed` rows the last that counts is used. Done does not depend on the queue file: an item a person takes out of the file keeps its state (item 135).
- An item that is not done by that rule, whose branch exists, which has no worktree and is not in the old layout, and whose last row is an `ok` end of `green` or `fix`, waits for a person as `ok_end`, not done: its PR may still be open, and the PR stage may have stopped before it pushed a change (item 158, escape E40). Only a `merged` or `closed` row, or a run that reads the merge, makes it done. Its `shipmaster pending` entry is a `pr_stage` entry whose `accepts` is `[]`.
- An item the journal knows that the queue file does not name (unlisted, item 135) never starts. The journal alone gives it no work-in-progress slot and no area; its worktree, held lock, running child or the old layout counts as for any item, listed or not.
- An item waits for a person when its last journal row is a `refused`, `failed` or `wrong test` end. A `retry` answer that holds (item 069) lets the queue start it once more after a `refused` or `failed` end, never after a `wrong test` end; only a verdict (item 146) does that. That includes a fresh item whose refused run left no branch.
- An item that keeps its worktree, whose run lock and item lock are both free, and which is in Now, is resumed by starting a child only when:
  - its last journal row is a start with no end, or an `interrupted` end, and that phase's two most recent ends are not both `interrupted`; or
  - its last row is an `ok` end of `red`.
  Any other last row waits for a person, because a rerun after the PR stage can start a paid fix or review (item 020). A `retry` answer that holds (item 069) lets the queue resume such an item once. Item 013 then picks the phase from facts: a resumed attempt whose commit had already landed goes on to the PR stage, at most once per interrupt.

### Limits across processes

- Session and runner slots are shared by every `shipmaster run` given `--queue=<file>`, whether the queue started it or a person did. A person's `--queue` with no value is the installation queue's file (item 161).
- Each agent session holds one session slot.
- Each `shipcraft pr` call holds one session slot and one runner slot, because it runs local CI and a local review session (item 009, facts 7 and 12, choice 4). A run always takes the session slot first, then the runner slot. It never waits while it holds a slot: if the runner slot is busy, it releases the session slot and tries again later.
- A run that finds no free slot prints one wait line and waits.
- A run that ends a session or a `shipcraft pr` call normally empties the slot's text and frees it. When a run dies, the kernel frees its slot but the text stays. A freed slot with text still counts as taken while the agent session or the `shipcraft pr` process group recorded in it is alive.
- A `shipmaster run` without `--queue` takes no slot and behaves as in 0.1. The only change is that every agent session's environment gains `SHIPMASTER_SESSION` and, for at least one release, `ORQ_SESSION`, both set to the item id (item 125). Since item 073, `shipmaster run` without `--dry-run` is refused when either is set.

### `shipmaster queue` and `shipmaster status`

- `shipmaster queue <file> [--once]` is one foreground process; `shipmaster start <file>` runs the same queue in the background, in a process group of its own, and returns once it holds its lock (item 143). It pulls from Now only, top to bottom. Next and Later are never pulled, and the size of the queue is separate from the limits.
  - It starts each item as a child, `shipmaster run <project path> <id> --worktree --queue=<file>` plus the file's run flags. Each child runs in its own process group, with stdin `/dev/null` and its output appended to `<file>.orq/logs/<project>-<id>.log`.
  - It prints one line when it starts a child and one line when the child ends.
- When the first Now item cannot start, because of an area, a limit or a fact, the queue starts the next item that can. It does not start the blocked one, and it says why that one waits. The queue prints one line for each Now entry that waits for an area or a fact, with `shipmaster status`'s reason text, and prints it again only when the reason changes (item 036). A limit wait and a wait for a person print no line; `shipmaster status <file>` shows them. The stale base has its own line per project (item 031).
- A child given `--queue` (or a person's run given `--queue` with no value, for the installation queue; item 161) takes the item's lock, `<file>.orq/items/<project>-<id>.lock`, before anything else of its run, and holds it until it exits. While that lock is held, a second run of the same item with `--queue` is refused in three lines that name the holder's pid.
- One queue plans a project at a time (item 163, ADR-018 decision 6): each `shipmaster queue` holds the project's `<git-common-dir>/orq/queue-project.lock` while its file names the project. A project another queue file's queue holds, or whose children (item locks in that file's folder) still run after that queue stopped, starts nothing here; its Now entries wait with `another shipmaster queue runs this project: <file> (pid <pid>)`. A `shipmaster run --queue=<file>` on a project whose lock another file's queue holds is refused. A hand run started while no queue holds the project still counts only against its own file's slots.
- The queue does not start the same item twice in one process, except once more per `retry` answer given after its last start (item 069).
- Stale base. Before the queue starts a fresh item (one with no branch yet), it runs `git fetch` of `origin`'s `main`, once per project per tick (a tick is each plan of the queue: at its start, at a child's end and every 30 s; item 031). The fetch changes only remote-tracking refs. If the local `main` is behind `origin/main`, the queue starts no fresh item in that project (resumes still run, because their branch already exists), and the wait reason names `git -C <project> pull --ff-only`. If the fetch fails, the queue compares with the last fetched `origin/main` and prints one notice for that tick. Without an `origin` remote, the check is skipped. shipmaster never moves `main`. The fetch is item 031's (`git fetch --refmap= --no-tags ... origin +refs/heads/main:refs/remotes/origin/main`, with no prompt), and runs only for a project with a fresh start in the plan. A project whose `origin/main` was never fetched and whose fetch fails holds its fresh items. The queue prints one line per project while a fresh item waits for its base (item 031).
- When the queue file stops parsing or fails validation while the queue runs, the queue starts nothing new and keeps its children. It prints one notice for each distinct file content, not one per tick. When the file is valid again, the queue goes on.
- The queue plans again when it starts, when a child ends, and every 30 s.
- It exits 0 when it has no live child, no item lock under `<file>.orq/items/` is held, and nothing can start, for example when its only remaining reason is a stale base.
- `--once` plans once, starts what it can, waits for the children it started, and exits without planning again.
- A second `shipmaster queue` on the same file is refused in three lines that name the first one's pid.
- On SIGINT, SIGTERM or SIGHUP, the queue stops starting items and does not signal its children. It prints one line for each child that keeps running, with its pid and log, then exits with 128 + n. A queue started later counts those children through their item locks and worktrees. The lines are `shipmaster queue: <project> <item> keeps running, pid <pid>, log <log>` and `shipmaster queue: stopped by <signal>; ...`. A second signal ends the queue at once. Under `nohup` the queue ignores SIGHUP (item 032).
- `shipmaster status <file> [--json]` is the read-only view (spec-04). For each Now, Next and Later entry, and each unlisted item of a project of the file (item 135), it prints one of: running, can start, waits (with the reason and the holder), waits for a person (with the reason), or done. It also prints each limit as used and allowed. It reads the held item locks of the file's folder as `shipmaster queue` does, so an item not in the file counts in its project and names its areas, and a project the file does not name, or a listing that fails, makes work in progress unknown (item 064).
  - `shipmaster status` holds a shared lock only for one read; a run that meets it tries again every 50 ms for at most 1 s, and is refused only when readers hold it at every try (a stopped `shipmaster status`, item 035); it checks the stale base against the last fetched `origin/main` and says so (item 031). It writes no file and does not fetch: the stale-base check uses the last fetched `origin/main`, and the view says so.
  - Its JSON carries a schema version.
- shipmaster never merges (ADR-009). No session receives a write command of shipmaster: `shipmaster queue`, `shipmaster run` (but not `shipmaster run --dry-run`, which writes nothing; item 073), `shipmaster answer` (item 069), `shipmaster close` (item 134), `shipmaster start` (item 143), `shipmaster item new` (item 105) and `shipmaster item ready` (item 106) refuse to run when `SHIPMASTER_SESSION` or `ORQ_SESSION` is set, and every agent session gets both (item 125). shipmaster sets both to `<item id>` on `shipcraft pr`; Shipcraft 2.97.0 passes `ORQ_SESSION` to the review session, its local CI and `gh` (item 036, measured), and was not measured with `SHIPMASTER_SESSION` (item 125, L3). Refusals are three lines: what, why, and next.

### The discovery card gate

Item 052. A project's table in the queue file may set `card_gate = true` (a TOML boolean, default `false`; any other type is refused in three lines, `projects.<name>.card_gate must be a boolean`). In a gated project, a fresh item starts from Now only when its item file has a complete discovery card. Without the key, nothing below applies.

- The card, read from the item file (fenced lines are never a heading, a bullet or a criterion, and end a bullet's text):
  - a `## Discovery card` section (the heading alone or followed by a space; it ends at the next `## ` line);
  - in it, a `- Problem` bullet and a `- Success signal` bullet, each with text: on its line after its first `:`, or on the indented lines that follow it, up to a blank line;
  - under `## Acceptance criteria`, at least one numbered line: 1 to 3 digits, at most one lowercase letter, `. `, then text.
  shipmaster counts these parts; it does not judge their text. Reading the card never refuses an item file.
- The gaps and their texts: `unread` (the item file cannot be read), `section` (`no ## Discovery card section`), `problem` (`no Problem bullet with text under ## Discovery card`), `signal` (`no Success signal bullet with text under ## Discovery card`) and `criteria` (`no numbered line under ## Acceptance criteria`).
- The planner's step, after "started already" and before the stale base, the area lock and the limits: a fresh start (no worktree) in a gated project whose card has gaps waits, with the reason `waits: discovery card: <gaps>`. A file that cannot be read waits as `unread`. A resume, a running item and an item that waits for a person are not gated. An item that waits on its card holds nothing.
- The queue reads the project checkout's item file, and prints `shipmaster queue: <project> <id> waits: discovery card: <gaps>`, again only when the text changes. When the card is the only reason left and no child runs, it exits 0 with its done line.
- A child `shipmaster run --queue` (not `--dry-run`) of a gated project checks the file its sessions will read, before its item lock: the checkout's without `--worktree`; with `--worktree` and no item branch, the file at `main` (so a card must be committed). A missing card, a file that cannot be read at `main`, or a branch check that fails is refused in three lines (`shipmaster refused: item <id> has no complete discovery card`), with no item lock, worktree or journal row. A run without `--queue` is never gated.

### The ready card

Item 102 (ADR-013). The item-files adapter reads, from every item file, each part that a RED needs, and the core says which are missing, each with a code, a text and who fills it (the owner, the PM or prep). Fences, headings and bullets follow the discovery card's rules above; the first section with a heading counts, but for the gate.

- The parts, in this order. The rows marked *behavior* are never a gap of a mechanical item.
  - `unread`: the item file cannot be read. It hides every other part.
  - `title_missing`, `title_too_long`, `title_is_id`: the first `# ` line is `# Item <id>: <title>`, the title has at most 60 characters, and it does not only repeat the id (the id, `item` and the id, or one word with no space that ends in the id; letter case and punctuation do not count).
  - `lane`, `area`: a `Lane:` line, and an `Area:` line with a name (`*` counts).
  - `section`, `problem`, `signal`, `criteria`: the discovery card's gaps, with their texts and rule.
  - `process`: a `- Process` bullet with text under `## Discovery card`, by the rule of `- Problem`.
  - `criteria_numbering`: no criterion number written twice under `## Acceptance criteria`.
  - `choices` (*behavior*): a numbered line under `## Choices`, or a `- choice <n>: <text>` line at column 0.
  - `frozen_interface` (*behavior*): the interface the sessions get has text.
  - `placeholders`: no `<fill:` marker up to the next `>` on its line, outside a fence and not right after a backtick.
  - `gate`, `gate_anchor`, `gate_result`, `gate_lines`, `lines_over`, `gate_cases` (*behavior*), `cases_over` (*behavior*), `adversarial` (*behavior*): a `## Pre-RED gate` section with one `- Anchor: <commit>`, `- Result: passed`, `- Product lines: <n>`, `- Cases: <n>` and `- Adversarial check: <commit>` line, in any order. A commit is 7 to 64 hex digits, a number ASCII digits that fit in 32 bits. A line written twice, also in a second gate section, counts as missing.
- The limits: a title has at most 60 characters, an item at most 24 cases, and the measured product lines times 1.36 are at most 1,000 (735 pass, 736 do not).
- The discovery card's optional `- Source: <label> | <url>` bullet is read too; it is never a gap.
- shipmaster counts these parts and checks none of them: the record is a claim. Nothing waits on the ready card yet. `shipmaster item check <project> <id>` shows it for one item, and `shipmaster status --json` for each item, from the file in the project's checkout (item 103). `shipmaster item new <project> <id> <slug>` writes a new file in the house form, whose gaps are the parts a person still writes (item 105). The check also looks whether the record's anchor is a commit on `main`, and counts the commits of `main` after it that change a path outside `docs/`; that count is a note only. A card can be marked ready only when the same file is on the `main` a fresh start reads, its anchor is on that `main`, and the item has not started, been delivered or closed (item 104). `shipmaster item ready <project> <id>` runs that check, with the queue's item locks, and moves the entry to the end of Now in the installation queue, else in the listed file of the working folder's project; it is refused inside an agent session. It takes the edit lock `<file>.orq/queue-edit.lock`, checks the edited file in memory with item 152's checks and the queue reader, and writes it by one rename after a last read that finds the same bytes. One window stays: an editor that saves between that last read and the rename loses its save (item 106).

### Running by hand

What a person must watch while the queue runs, from the rules above.

- The stale-base pull. shipmaster never moves `main`. When the local `main` is behind `origin/main`, no fresh item of that project starts until the person runs `git -C <project> pull --ff-only`. The queue prints one `waits for its base` line, and it exits 0 when that is the only reason left, so a queue that ends early may only be waiting for this pull (item 031).
- A held item lock. An item lock stays held while its `shipmaster run` lives, and the kernel frees it when the run exits, even when it dies (item 027). A queue that dies leaves its children running, and they keep their locks. A new queue counts them and does not start them twice, and it does not exit 0 while a lock is held: it prints `shipmaster queue: waiting for item locks: ...` (item 030). To stop one run, use the pid its refusal or `shipmaster status <file>` names: first check that pid `<pid>` is still that shipmaster run (`ps -p <pid>`), because a pid can be reused, then `kill -INT <pid>` stops its session and records the attempt as `interrupted` (item 027).
- A queue from `shipmaster start`. It outlives the terminal `start` was typed in, and its lines go to `<file>.orq/queue.log`. `kill -INT <pid>`, with the pid `start` names, stops it as Ctrl-C stops a queue typed by hand; its children keep running (item 143).
- The keep-running lines after a signal. Ctrl-C stops new starts only. Each `keeps running` line names a child that still runs, with its pid and log, and the `stopped by` line counts them. Without `nohup`, `tmux` or `screen`, a closed terminal loses these lines; `shipmaster status <file>` still shows the children (item 032).
- A run stopped by a signal leaves an `interrupted` row. The queue resumes such an item in Now, which can start a new agent session and cost money, unless that phase's two most recent ends are both `interrupted`; then it waits for a person (section "In progress, done, and waiting for a person", item 013; the first open question).
- Exit 0 means the queue has nothing left to start, not that its items succeeded. An item that waits for a person stays in Now until the person acts; `shipmaster status <file>` names the reason. A child refused before its first journal row, for example for a missing item file, leaves no row: `shipmaster status` shows it as `can start (fresh)` with no reason, and the next `shipmaster queue` starts it again. Its log, `<file>.orq/logs/<project>-<id>.log`, says why it ended.

## Acceptance criteria

All criteria use fake `shipcraft`, `gh`, `git` remotes, `codex` and `claude`, as the 0.1 items do.

1. Three Now items of one project with distinct areas, project limit 2: exactly 2 children start. When one worktree is removed, the third starts.
2. Items only in Next and Later, with every limit free: 0 children start, and `shipmaster queue` exits 0.
3. Two projects with 2 Now items each, overall limit 2 and project limits 2: exactly 2 children start.
4. Two items that share an area at the top of Now, and a third with another area, limits 2: the first and the third start, and `shipmaster status` names the first as the holder of the second's area.
5. An item with no `Area:` line and another item of the same project, limits 2: exactly 1 starts.
6. An item whose branch is checked out in the project checkout: it counts toward work in progress and holds the whole project, so 0 other items of that project start.
7. An item started with `Area: a`, whose `Area:` line a person then edits to `b`: an item with area `a` still does not start while the first is in progress.
8. An item whose branch exists and has no worktree: 0 starts, and `shipmaster status` names the reason.
9. An item whose last row is `refused`, `failed` or `wrong test`, with no answer that passes it: 0 starts over 10 ticks and over 2 new queue processes, and `shipmaster status` lists it as waiting for a person.
10. A worktree whose last row is `interrupted` and whose locks are free: exactly 1 child resumes it. After two `interrupted` ends of that phase in a row: 0 children start.
11. A worktree whose last row is an `ok` end of `green` or `fix` and whose locks are free: 0 starts, and it waits for a person.
12. A child spawned that has not made its worktree yet: it counts toward the limits and its areas. With limit 2 and 3 Now items, still exactly 2 children.
13. SIGKILL the queue right after a spawn, before the worktree exists, then restart it: 0 duplicate children once the child holds its item lock, and no extra work in progress. A second child started in the moments before that is refused by item 027's lock before any worktree, journal row or session (item 032).
14. SIGKILL the queue and its children between the RED commit and the GREEN, then restart: the item ends with exactly 1 RED commit and 1 GREEN commit.
15. Session limit 1, two `shipmaster run --queue` with fake agents: the two sessions never overlap (by their recorded start and end times), and the waiting run prints its wait line exactly once.
16. Session limit 1: a fake agent session and a fake `shipcraft pr` are never alive at once.
17. Runner limit 1, two runs that reach `shipcraft pr`: the two fake `shipcraft pr` calls never overlap, and neither run holds a session slot while it waits for the runner slot.
18. A `shipmaster run --queue` killed with SIGKILL during a fake session whose process group lives on: no other run takes that slot while the group lives, and exactly 1 run takes it within one poll after the group ends.
19. A limit outside its bound (for example `sessions = 3`) is refused in three lines, and 0 children start.
20. The queue file is made invalid while 2 children run: over 10 ticks there are 0 new starts, 2 children still alive, and exactly 1 notice. A different invalid content gives 1 more notice.
21. Local `main` behind `origin/main`: 0 fresh starts in that project, while a resumable worktree of that project is still resumed, and the wait reason names `git -C <project> pull --ff-only`. A failing fetch: the last fetched `origin/main` decides, with 1 notice per tick at most.
22. A Now item moved to Later while its child runs: the child is not stopped, and no Later item starts.
23. SIGINT to the queue with 2 live children: 0 signals reach the children, the queue exits 130 and prints 2 keep-running lines, and a new queue starts no duplicate.
24. A second `shipmaster queue` on the same file, and a second `shipmaster run --queue` of an item whose lock is held: each is refused in three lines that name the holder's pid.
25. `shipmaster status` twice on the same facts: identical output, 0 files written, 0 fetches. Its `--json` passes the check of its schema table (item 028).
26. A queue file inside a project or a `<project>.orq` folder is refused in three lines.
27. `shipmaster queue` with `SHIPMASTER_SESSION` or `ORQ_SESSION` set is refused in three lines, and every fake agent session sees both in its environment (item 125).
28. Across every binary case of this spec, 0 recorded fake `gh` or `shipcraft` calls merge anything (ADR-009).
29. Every locked 0.1 case keeps passing, and a `shipmaster run` without `--queue` touches nothing under any `.orq` folder of a queue file.

## Out of scope

- Editing the queue from shipmaster (add, move, remove): a person edits the file.
- Limits and areas for a hand run without `--queue`: it counts toward work in progress only through its worktree or checked-out branch, and it takes no slot.
- The check that the RED covers each criterion of the discovery card (item 052, Choice 9), the inbox with `shipmaster pending` and `shipmaster answer`, the board, and fairness between projects. These are later 0.2 specs.
- Areas derived from the paths an item changes.
- Moving or pulling `main`, an automatic merge, release, a daemon, and more than one machine.

## Open questions

- Ctrl-C on the queue. Should it stop only new starts, as specified, or forward the signal to the children, which leaves `interrupted` rows that the next queue resumes as new paid sessions? Settled as specified: only new starts stop, and no signal is forwarded (item 032).
- Do children in their own process groups survive a closed terminal on macOS? This is measured in the loop item. If they do not, the spec tells people to run `shipmaster queue` under `nohup` or `tmux`. Children survive it (item 030 fact 5, item 032 fact 6). Without `nohup`, `shipmaster queue` stops on the hangup as on SIGINT (exit 129), and its lines are lost; `shipmaster status <file>` shows the children. To keep the queue running past a closed terminal, start it with `shipmaster start <file>` (item 143), or run it under `nohup`, `tmux` or `screen` (item 032).
- Should the overall default stay at 2, or be 1 while the pilot runs?
- After a reboot during the merge wait, the last row is `ok`, so the item waits for a person. Should the inbox spec record why an item stopped, so that the queue can resume the merge wait by itself? Item 053: shipmaster pending lists such an item as pr_stage; a resume of the merge wait without a person waits for 053b's answers (item 069). Item 066: shipmaster pending shows the PR its queue log names, and lists a merge that a live shipmaster run waits for as merge_wait. Item 069: shipmaster answer <file> <id> retry lets shipmaster queue resume such an item once.
