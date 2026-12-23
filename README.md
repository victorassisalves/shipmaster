# Shipmaster

Shipmaster (formerly Shipcraft Orchestrator) takes a ready item to merge through the [Shipcraft](https://github.com/victorassisalves/shipcraft) flow: spec, RED, GREEN, PR, CI, review and merge. Code owns the queue and the state; a model is called only for judgement.

Status: an early pilot. `shipmaster --version` prints the version you run; the releases are in `CHANGELOG.md`. `shipmaster run` takes one item to merge (0.1 Pilot), and `shipmaster queue` runs a queue of items within limits (0.2 Flow, in progress). See `docs/roadmap.md`.

## Platforms

- macOS and Linux are supported. CI runs the full test suite on both on every PR.
- Windows is supported only through WSL for now, where shipmaster is a Linux program and every path given to it is a WSL path. shipmaster calls `/bin/kill` and `/bin/sh` by path and uses Unix-only file and process APIs, all through its support layer (`shipmaster-platform`): natively on Windows the workspace compiles, and each of those operations refuses with a message that names WSL.
- Native Windows comes in stages (`docs/adr/adr-011.md`). Stage 1 has started: a Windows CI job checks that `shipmaster-core` compiles and runs its tests. The support layer (`shipmaster-platform`, items 077 and 091) holds every OS-specific operation, so the whole workspace compiles there and CI checks it; on Windows shipmaster refuses with a message that names WSL. Stage 2 (a native port) is planned.

## Prerequisites

shipmaster starts other programs and looks each one up on `PATH` by name:

- `git`, for branches, worktrees, commits and the base fetch;
- `gh`, signed in to the project's GitHub host, to read the PR, its CI and its review;
- `shipcraft`, the gate each project uses (measured with Shipcraft 2.97.0; `--draft` needs 2.98.0 or later);
- the agent CLI that the project's `.shipcraft.toml` `[roles]` names for each phase: `codex` or `claude`.

Building shipmaster needs the Rust toolchain pinned in `rust-toolchain.toml` (see Develop).

## Principles

- **A deterministic pipeline.** State comes from durable facts (git, Shipcraft, CI, review), never from an agent's own account of its work.
- **A thin layer over the agent CLIs.** Shipmaster starts headless sessions of existing agents; it has no agent loop of its own.
- **Shipcraft is the only gate.** Shipmaster talks to it through its command line and never edits locks, hooks or config.
- **Ports and adapters.** One core, one command interface; the command line, the board and the MCP server are thin adapters.

## Layout

| Path | What it is |
|---|---|
| `crates/shipmaster-core` | Item state machine, scheduler and ports. No git hosting, agents or interface. |
| `crates/shipmaster-cli` | The `shipmaster` command line, a thin adapter over the core. |
| `crates/shipmaster-adapter-*` | One crate per outside system: git, GitHub, Shipcraft, the agents, item files, the journal and notices. |
| `crates/shipmaster-arch` | Architecture tests that enforce the blueprint. |
| `architecture/blueprint.toml` | Layers, their crates and what each may depend on. |
| `docs/architecture.md` | The blueprint explained, and how to change it. |

The product is Shipmaster (ADR-016). Its command is `shipmaster` (item 123), with no `orq` alias.

## Commands

These are the commands `shipmaster` has today. Their lines and exit codes are in `docs/specs/spec-04-cli.md`.

- `shipmaster run <project> <item>` takes one item through the pipeline. Its flags:
  - `--dry-run` prints the item's lane and the project's roles, and starts no session.
  - `--worktree` runs the item in its own git worktree, `<main checkout>.orq/item-<id>`.
  - `--pack` gives each session a context pack.
  - `--draft` starts a draft GREEN beside the RED (a trial; see below).
  - `--ci-cap=<n>` and `--review-cap=<n>` set the fix round caps, 1 to 5, default 2.
  - When the base branch's `.shipcraft.toml` leaves the suite to GitHub checks (`[execution] ci = "github"` with `suite_checks`), CI passes only when `shipcraft/ci` and every named check are green, and a CI fix round gets the failed GitHub Actions run's log (item 118). A check that failed only because GitHub gave a job no runner starts no fix session (item 136); shipmaster reruns those jobs, at most twice (item 137).
  - `--merge-wait=<minutes>` stops the merge wait after that many minutes, 0 to 10080. By default there is no limit.
  - `--notify=<program>` runs a program of yours at a cap, when the merge wait starts and at its limit.
  - `--queue=<file>` takes the slots of a queue file. `shipmaster queue` passes it for you. `--queue` with no value takes those of the installation queue.
- `shipmaster queue <file> [--once]` runs the queue file's Now items within its limits, and adds the file's path to the list `~/.shipmaster/queues`.
- `shipmaster start <file>` runs `shipmaster queue <file>` in the background, with its lines in `<file>.orq/queue.log`, and returns once that queue holds its lock; when a queue already runs on the file, it says which one.
- `shipmaster status <file> [--json]` shows what runs, what waits and why. It is read-only.
- `shipmaster pending <file> [--json]` lists what waits for a person, with the evidence to decide. It is read-only.
- `shipmaster wait [<file>] <project> <id> [--after-merge] [--timeout=<minutes>]` waits until the item is done, ready to merge, needs a person or stopped, and says so with its exit code and two lines. It is read-only.
- With no `<file>`, `status`, `pending`, `wait`, `watch`, `queue`, `start`, `answer` and `close` read the installation queue, `queue/queue.toml` in Shipmaster's data folder, when it exists: `SHIPMASTER_HOME`, else `~/Library/Application Support/Shipmaster` on macOS or `$XDG_DATA_HOME/shipmaster` (else `~/.local/share/shipmaster`) on Linux. Without it, inside a project of a listed queue file, `status`, `pending` and `wait` use that file, and the other commands need `<file>`. `close` takes its first word as `<file>` unless it is a project name; type `./<name>` for a file named like one.
- `shipmaster answer <file> <id> <choice> [--note] [--json]` answers one entry of `shipmaster pending` with `retry` or `hold`, with `test_wrong` or `test_right` for a test that a session reported as wrong, or with `change`, which needs `--note`, for a change to a PR that waits for the merge. With `--note`, every answer but `hold` takes a note from standard input for the next session of the item. With `--json` it prints a `shipmaster-answer` document.
- `shipmaster watch <file> <project> <id> [--json] [--after=<cursor>] [--limit=<n>] [--follow]` shows the events of an item's agent sessions. It is read-only.
- `shipmaster close <file> <project> <id>... --from-report|--pr=<number>` records old items as delivered, with their evidence. A person runs it, outside every agent session.
- `shipmaster item check <project> <id> [--json]` lists what the item file still needs before its RED: each missing part of the ready card and who fills it, and whether the card can be marked ready: the same file on `main`, its anchor on `main`, and an item that has not started, been delivered or closed. It is read-only.
- `shipmaster item new <project> <id> <slug> [--json]` writes a new item file, `docs/items/item-<id>-<slug>.md`, in the house form, so `shipmaster item check` lists what it still needs. It never overwrites a file, never commits, and does not run inside an agent session.
- `shipmaster item ready <project> <id> [--json]` moves the entry of a card that can be marked ready to the end of `now` in the installation queue, or in the listed queue file of the working folder's project, and says which file it changed. It keeps every other byte of the file, and does not run inside an agent session.
- `shipmaster report <project> [<item>] [--json]` prints attempts, fix rounds, time, tokens and known cost per item.
- `shipmaster --version` prints the version.

Under `--json`, `shipmaster status`, `shipmaster pending`, `shipmaster report`, `shipmaster answer`, `shipmaster item check`, `shipmaster item new` and `shipmaster item ready` print one document on stdout. On a refusal (exit 1) or a usage error (exit 2) it is a `shipmaster-error` document with a stable `code`, and stderr stays empty (spec-04, item 082).

`shipmaster doctor` is in the spec but not delivered yet.

## Queue

`shipmaster queue` takes items from a queue file and runs each as `shipmaster run --worktree`, within limits. Each project must use Shipcraft. The full rules are in `docs/specs/spec-05-queue-and-limits.md`, and the commands' lines and exit codes in `docs/specs/spec-04-cli.md`.

Build the command with `cargo build --release -p shipmaster-cli`; it is `target/release/shipmaster`. Put it on your PATH, or use its full path in the commands below.

Write the queue file outside every project and outside every `<project>.orq` folder, for example `~/queues/queue.toml`. The installation queue, `queue/queue.toml` in Shipmaster's data folder, has the same form; the queue commands above read it when `<file>` is left out:

```toml
[projects.app]
path = "../projects/app"   # relative to this file's folder, or absolute; `~` is not expanded
wip = 2                    # this project's work in progress, 1 to 2
card_gate = true           # a fresh item starts only with a complete discovery card (item 052)

[projects.site]
path = "../projects/site"

[limits]
wip = 2         # work in progress overall, 1 to 4
sessions = 2    # local agent sessions at once, 1 to 2
runners = 1     # shipcraft pr calls at once, 1 to 2

[run]
flags = ["--pack", "--ci-cap=3"]   # only --pack, --draft, --ci-cap=, --review-cap=, --merge-wait= and --notify=
# The draft trial (items 049 to 051): add "--draft" to flags.
# - --draft applies to every project of this file. Before adding it, check that each listed
#   project sets [roles] green_start = "beside-red" and that its `shipcraft status` prints
#   `green start: beside the RED`; otherwise run the trial from a queue file that lists only
#   that project.
# - Set [limits] sessions = 2 (with 1, every draft ends not_started). A draft starts only when
#   no other item of the queue holds a session at that moment. Keep "--draft" in flags until
#   `shipmaster report` prints `draft trial: items with a started draft` 10 or more; items whose
#   draft did not start do not count.
# - Revert (the two steps below) when any of these holds; each reads `shipmaster report`:
#   - rule 1: for any of the first 3 items, in the report's order, whose `draft:` line says
#     `laid`, `skipped` or `apply_failed` and has a known `critical path`, that critical path
#     is longer than the no-draft median on the `draft trial: critical path median` line, the
#     second time there (the one right before `over <k> items with no draft`; when it is
#     `unknown`, rule 1 cannot be read from the report) (it already includes the join time, so
#     this is the join costing more than the time it removed);
#   - rule 2: more than 3 of 10 items needed more after the join (`draft trial: items with a
#     started draft that needed more after the join`);
#   - rule 3: more than 2 wrong-test redos in 10 (`repair REDs after the join` on that line
#     counts shipmaster's; a redo run by hand shows only in the item's Shipcraft lines);
#   - rule 4: an escape traces back to a draft reading the lock forced the GREEN to keep
#     (counted by hand).
# - Stop the trial (drop "--draft"; keep green_start) when a started draft's `draft:` line is
#   `skipped (the draft session could not be waited for: …)`, or `skipped (the draft session
#   ended: exit …)` and the kept draft folder shows a setup failure (a login or an env var,
#   codex or claude missing or too old for a flag shipmaster passes, an MCP it needs). Also check any
#   `laid` line with `laid 0, conflicts 0`: the draft laid no path. Fix it, add "--draft" again
#   and count the 10 by hand from the next started draft.
# - Reverting is two steps: drop "--draft" from flags, then one mechanical commit that removes
#   green_start from [roles], runs `shipcraft init` and commits what it rewrites, while no lock
#   is open (`shipcraft status`: `AGENTS.md block: current`, and no `green start: beside the
#   RED`). While the key is set, every `shipmaster run` of the project carries --draft, hand reruns
#   and resumes included: a GREEN started without it gets the beside-red brief and no
#   RED_START_LINE.

[queue]
now = ["app 001", "site 003"]
next = ["app 002"]
later = []
```

Every table and key is optional, except `path` for each project; a missing limit takes the default shown. An entry is `"<project> <item id>"`. The queue pulls from `now` only, top to bottom; `next` and `later` are never started. shipmaster writes the file only on `shipmaster item ready <project> <id>`, which moves a ready card's entry to the end of `now` in the installation queue, or in the listed file of the working folder's project, and keeps every other byte; move the other entries by hand.

Each entry's item is the file `docs/items/item-<id>-*.md` in that project. The item file can name its areas with an `Area:` line in its header, before the first `## ` heading, for example `Area: journal, cli`. Two items that share an area of one project do not run together; an item with no `Area:` line holds the whole project. An item that fixes behavior a release already shipped says so with a `Fixes release:` header line (the release tag, or `unknown`) and an optional `Reported at:` line (a time like `2026-10-31T00:36-03:00`); shipmaster then checks that the tag exists in the clone before any session and locks the RED with `shipcraft red --fix [--reported-at <time>] [--fixes-release <tag>]` (measured with Shipcraft 2.97.0).

Start the queue with `shipmaster start <file>`: it runs in the background, outlives the terminal, and `kill -INT <pid>` with the pid it prints stops it. A queue typed by hand as `shipmaster queue <file>` needs a terminal that stays open, under `tmux` or `screen`, or under `nohup`; without one of them, a closed terminal stops it (its children keep running).

```sh
shipmaster start ~/queues/queue.toml              # the queue in the background; its lines go to ~/queues/queue.toml.orq/queue.log
tmux new -s shipmaster 'shipmaster queue ~/queues/queue.toml'   # or by hand: nohup shipmaster queue ~/queues/queue.toml >> ~/queues/queue.out 2>&1 &
shipmaster status ~/queues/queue.toml             # read-only view: what runs, what waits and why
shipmaster pending ~/queues/queue.toml            # read-only: what waits for a person, with its id and evidence
shipmaster answer ~/queues/queue.toml <id> retry  # or hold: keep the entry waiting
tail -f ~/queues/queue.toml.orq/logs/app-001.log   # one item's output
```

`shipmaster queue ~/queues/queue.toml --once` plans once and waits for what it started. Exit 0 says only that nothing is left to start: read each item's log to see how it ended. Ctrl-C stops new starts and leaves the children running; a new `shipmaster queue` counts them and does not start them twice. Before a fresh item starts, the queue fetches `origin`'s `main`; when the local `main` is behind, it waits for you to run `git -C <project> pull --ff-only`.

Not every entry takes `retry`: `shipmaster pending` names the action each one expects. `retry` lets `shipmaster queue` start the item once more; `hold` keeps it waiting until a new journal row gives the entry a new id. When the file's run flags carry `--notify=<program>`, `shipmaster queue` also runs `<program> pending <id>` once for each new wait that `shipmaster pending` lists.

## Draft beside the RED (trial)

`shipmaster run <project> <item> --draft` is a trial, off by default (item 049): shipmaster starts a second GREEN session, the draft, in its own worktree `<main checkout>.orq/draft-<id>` before the RED session. The draft writes code from the item file without seeing the tests. After the RED commit, shipmaster lays the draft's changes over it with `git apply --3way`, leaving out every path the lock lists, and a new GREEN session continues from there. shipmaster refuses `--draft` unless the project's `.shipcraft.toml` sets Shipcraft's `[roles] green_start = "beside-red"` (Shipcraft 2.98.0 or later; then run `shipcraft init` and commit what it rewrites). Under `--queue`, the draft holds a session slot of its own, and only when a second one is free for the RED; otherwise no draft starts (item 050). Details and the trial's revert rules are in `docs/agents/README.md`.

## Develop

Requirements: the Rust toolchain pinned in `rust-toolchain.toml`, [cargo-nextest](https://nexte.st) and [Shipcraft](https://github.com/victorassisalves/shipcraft).

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
```

This repository uses Shipcraft: a behavior change starts with a failing test and `shipcraft red`. See `AGENTS.md`.

## Process

- Trunk-based: short branches, squash merge to `main`.
- [Conventional Commits](https://www.conventionalcommits.org) in commits and PR titles.
- [Semantic Versioning](https://semver.org), with releases opened by release-please. The version lives in `version.txt`.
- Code, comments, commits and command line output are in English. Interface texts live in catalogs per language.

## License

MIT. See `LICENSE`.
