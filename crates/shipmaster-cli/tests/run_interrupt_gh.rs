#![cfg(unix)]
include!("fixtures/me.rs");

#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use support::*;
const BIN: &str = env!(concat!("CARGO_BIN_EXE_", me!()));
const ITEM: &str = "docs/items/item-002-rounds-and-sha.md";
const BRANCH: &str = "item/002-rounds-and-sha";
const LOCK: &str = ".shipcraft/locks/66a3beb6a1da.json";
// Fixture copied from run_pr.rs without changing that locked test file.
fn record(c: &Case, name: &str) -> String {
    format!(
        "printf '%s\\n' \"$@\" >> {}\n",
        quote(&c.root.join(format!("{name}.calls")))
    )
}
fn agent_record(c: &Case, name: &str) -> String {
    format!(
        "{}printf 'run\\n' >> {}\n",
        record(c, name),
        quote(&c.root.join(format!("{name}.runs")))
    )
}
fn git_guard(c: &Case) -> String {
    format!(
        "[ \"$(git rev-parse --show-toplevel)\" = {} ] || exit 97\n",
        quote(&c.project)
    )
}
fn codex_result() -> String {
    format!(
        r#"out=
while [ $# -gt 0 ]; do if [ "$1" = -o ] && [ $# -gt 1 ]; then out=$2; fi; shift; done
[ -n "$out" ] || exit 97
/bin/cat {} > "$out"
/bin/cat {}
exit 0
"#,
        quote(&fixture("codex-red-last-message.txt")),
        quote(&fixture("codex-red-events.jsonl"))
    )
}
fn green_file() -> &'static str {
    "/bin/mkdir -p 'crates/demo/src'\nprintf 'GREEN code\\n' > 'crates/demo/src/green.rs'\n"
}
fn prepare(c: &Case, mode: &str) {
    c.init();

    let config = include_str!("fixtures/shipcraft.toml");
    c.write(".shipcraft.toml", config);
    c.write(ITEM, include_str!("fixtures/item-002-rounds-and-sha.md"));
    c.write(
        ".shipcraft/briefs/red.md",
        include_str!("fixtures/brief-red.md"),
    );
    c.write(
        ".shipcraft/briefs/green.md",
        include_str!("fixtures/brief-green.md"),
    );
    c.write(".gitignore", "ignored/\n");
    c.git(&["add", "--all"]);
    c.git(&["commit", "-m", "baseline"]);
    c.script(
        "shipcraft",
        &format!(
            r#"{}case "$1" in
status)
  {status_hold}
  if [ -f '{}' ] && /usr/bin/cmp -s '{}' {}; then /bin/cat {}; else /bin/cat {}; fi ;;
red)
  /bin/mkdir -p '.shipcraft/locks'
  /bin/cp {} '{}'
  /bin/cat {}
  /bin/cat {} >&2 ;;
pr)
{}
;;
*) exit 97 ;;
esac
"#,
            record(c, "shipcraft"),
            LOCK,
            LOCK,
            quote(&fixture("lock-open.json")),
            quote(&fixture("status-open-lock.txt")),
            quote(&fixture("status.txt")),
            quote(&fixture("lock-open.json")),
            LOCK,
            quote(&fixture("red-stdout.txt")),
            quote(&fixture("red-stderr.txt")),
            pr_script(c, mode),
            status_hold = if mode == "status" {
                hold(c, false)
            } else {
                String::new()
            }
        ),
    );
    c.script(
        "codex",
        &format!(
            r#"{}{}case "$*" in
*'You are the GREEN session.'*)
{};;
esac
/bin/mkdir -p 'crates/demo/tests'
printf 'RED test\n' > 'crates/demo/tests/red case.rs'
{}
"#,
            git_guard(c),
            agent_record(c, "codex"),
            "exit 97\n",
            codex_result()
        ),
    );
    c.script("claude", &format!("{}{}{}git add --all || exit 97\ngit commit -q -m 'feat: GREEN by the fake claude' || exit 97\n/bin/cp {} '{LOCK}' || exit 97\ngit add -- '{LOCK}' || exit 97\ngit commit -q -m 'chore(shipcraft): close lock 66a3beb6a1da' || exit 97\n/bin/cat {}\nexit 0\n", git_guard(c), agent_record(c,"claude"), green_file(), quote(&fixture("lock-closed.json")), quote(&fixture("claude-green-result.json"))));
    fs::create_dir(c.root.join("tmp")).unwrap();
    gh_fake(c, mode);
}

const H: &str = "68d2538787714139583150e290eeaac5d4742506";
const D: &str = "d3ac435cd63faaaccdb3a882b31492ddcb140be8";
const C: &str = "shipcraft refused: PR #8 is not ready: review requested changes\nWhy: merging requires green CI and review on the latest PR commit\nNext: fix what the layer reported, commit and run shipcraft pr again";
fn pr_script(c: &Case, mode: &str) -> String {
    let end = if mode == "pr" {
        hold(c, false)
    } else if mode == "review" {
        format!(
            "/usr/bin/sed '$d' {} | /usr/bin/sed '$d' | /usr/bin/sed '$d'\n/bin/cat {} >&2\nexit 1",
            quote(&fixture("shipcraft-pr-changes-requested.txt")),
            quote(&c.root.join("pr-refusal.txt"))
        )
    } else {
        format!(
            "/bin/cat {}\nexit 0",
            quote(&fixture("shipcraft-pr-approve.txt"))
        )
    };
    fs::write(c.root.join("pr-refusal.txt"), format!("{C}\n")).unwrap();
    format!(
        r#"[ "$#" = 5 ] && [ "$2" = --title ] && [ "$4" = --body ] || exit 97
case "$5" in /*) ;; *) exit 97;; esac
case "$5" in {}/*) exit 97;; esac
[ -f "$5" ] || exit 97
/bin/cp "$5" {}
{end}"#,
        quote(&c.project),
        quote(&c.root.join("pr-body.txt"))
    )
}
fn gh_fake(c: &Case, mode: &str) {
    let second = if mode == "closed" {
        "pr-view-13-closed-made.json"
    } else if mode == "merge" {
        "pr-view-13-open-made.json"
    } else {
        "pr-view-13-merged.json"
    };
    let status = if mode == "review" {
        "status-d3ac435-review-failure.json"
    } else {
        "status-68d2538-success.json"
    };
    c.script(
        "gh",
        &format!(
            r#"{}{}head=$(git rev-parse HEAD) || exit 97
case "$1:$2" in
pr:view)
 [ "$#" = 5 ] && [ "$4" = --json ] && [ "$5" = number,state,headRefOid,mergeCommit,url ] || exit 97
 printf 'view\n' >> {}
 n=$(( $(/usr/bin/wc -l < {}) ))
 case "$n" in
  1) [ "$3" = '{}' ] || exit 97; {first_hold} /usr/bin/sed "s/{H}/$head/g" {} ;;
  2) [ "$3" = 13 ] || exit 97; {merge_hold} /usr/bin/sed "s/{H}/$head/g" {} ;;
  *) exit 97 ;;
 esac ;;
api:*)
 [ "$#" = 2 ] && [ "$2" = "repos/{{owner}}/{{repo}}/commits/$head/status?per_page=100" ] || exit 97
 {status_hold}
 /usr/bin/sed "s/{H}/$head/g;s/{D}/$head/g" {} ;;
*) exit 97 ;;
esac
"#,
            git_guard(c),
            record(c, "gh"),
            quote(&c.root.join("gh.views")),
            quote(&c.root.join("gh.views")),
            BRANCH,
            quote(&fixture("pr-view-13-open-made.json")),
            quote(&fixture(second)),
            quote(&fixture(status)),
            first_hold = if matches!(mode, "first" | "ignore") {
                hold(c, mode == "ignore")
            } else {
                String::new()
            },
            merge_hold = if mode == "merge" {
                hold(c, false)
            } else {
                String::new()
            },
            status_hold = if mode == "api" {
                hold(c, false)
            } else {
                String::new()
            }
        ),
    );
}
fn command(c: &Case, item: &str) -> Command {
    let mut cmd = c.clean_command(Path::new(BIN), &c.project);
    cmd.env(
        "PATH",
        format!(
            "{}:{}",
            c.root.join("bin").display(),
            c.root.join("tools").display()
        ),
    )
    .env("TMPDIR", c.root.join("tmp"))
    .args(["run", c.project.to_str().unwrap(), item]);
    for name in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
        "GH_HOST",
        "GH_REPO",
        "GH_CONFIG_DIR",
    ] {
        cmd.env_remove(name);
    }
    cmd
}

// Copied from run_rerun.rs: its locked fixture models a job that got no runner.
mod rerun {
    use super::*;
    use serde_json::{Value, json};
    const H: &str = "68d2538787714139583150e290eeaac5d4742506";
    const RECHECK: &str = "ci = \"github\"\nsuite_checks = [\"suite\"]";
    const CHECK_URL: &str = "https://github.com/o/r/actions/runs/4242/job/301";
    const SUITE_REFUSAL: &str = "shipcraft refused: PR #13 is not ready: GitHub check suite failed; review did not run\nWhy: merging requires green CI and review on the latest PR commit\nNext: fix what the layer reported, commit and run shipcraft pr again\n";
    fn put(c: &Case, name: &str, text: &str) {
        fs::write(c.root.join(name), text).unwrap();
    }
    fn prepare(c: &Case, base: &str, tree: Option<&str>) {
        c.init();
        let config = include_str!("fixtures/shipcraft.toml");
        c.write(".shipcraft.toml", &config.replace("ci = \"local\"", base));
        c.write(
            "docs/items/item-901-readme-word.md",
            include_str!("fixtures/item-901-readme-word.md"),
        );
        c.write("README.md", "teh word\n");
        c.write(".gitignore", "ignored/\n");
        c.git(&["add", "--all"]);
        c.git(&["commit", "-m", "baseline"]);
        c.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        if let Some(tree) = tree {
            c.write(".shipcraft.toml", &config.replace("ci = \"local\"", tree));
            c.git(&["add", "--all"]);
            c.git(&["commit", "-m", "working tree config"]);
        }
        fs::create_dir(c.root.join("tmp")).unwrap();
        c.script("codex", "exit 97");
        c.script(
            "shipcraft",
            &format!(
                r#"printf '%s\n' "$@" >> {calls}
case "$1" in
status) /bin/cat {status} ;;
pr)
 printf 'pr\n' >> {prs}
 n=$(( $(/usr/bin/wc -l < {prs}) ))
 /bin/cat {root}/pr.out.$n
 /bin/cat {root}/pr.err.$n >&2
 exit "$(/bin/cat {root}/pr.code.$n)" ;;
*) exit 97 ;;
esac"#,
                calls = quote(&c.root.join("shipcraft.calls")),
                status = quote(&fixture("status.txt")),
                prs = quote(&c.root.join("shipcraft.prs")),
                root = quote(&c.root)
            ),
        );
        c.script("claude", &format!(r#"printf 'run\n' >> {runs}
case "$*" in
*'You are the FIX session'*)
 printf 'fix\n' >> {fixes}
 n=$(( $(/usr/bin/wc -l < {fixes}) ))
 for arg do case "$arg" in 'You are the FIX session'*) printf '%s' "$arg" > {root}/claude.fix-prompt.$n ;; esac; done
 printf 'fixed\n' >> README.md
 git add README.md && git commit -q -m "fix: by the fake claude $n" || exit 97 ;;
*'You are the MECHANICAL session.'*)
 printf 'the word\n' > README.md
 git add README.md && git commit -q -m 'docs: fix a word in the README' || exit 97
 git rev-parse HEAD > {root}/g1 ;;
*) exit 97 ;;
esac
/bin/cat {result}"#,
        runs=quote(&c.root.join("claude.runs")), fixes=quote(&c.root.join("claude.fixes")),
        root=quote(&c.root), result=quote(&fixture("claude-green-result.json"))));
        c.script("gh", &format!(r#"printf '%s\n' "$@" >> {calls}
head=$(git rev-parse HEAD) || exit 97
case "$1:$2" in
run:rerun)
 [ "$#" = 4 ] && [ "$3" = 4242 ] && [ "$4" = --failed ] || exit 97
 {held} ;;
pr:view)
 [ "$#" = 5 ] && [ "$4" = --json ] && [ "$5" = number,state,headRefOid,mergeCommit,url ] || exit 97
 printf 'view\n' >> {views}
 n=$(( $(/usr/bin/wc -l < {views}) ))
 /usr/bin/sed "s/{H}/$head/g" {root}/view.json.$n ;;
api:*)
 [ "$#" = 2 ] || exit 97
 case "$2" in
 "repos/{{owner}}/{{repo}}/commits/$head/status?per_page=100") kind=status ;;
 "repos/{{owner}}/{{repo}}/commits/$head/check-runs?check_name=suite&filter=latest&per_page=100") kind=checks ;;
 "repos/{{owner}}/{{repo}}/actions/runs/4242") kind=action ;;
 "repos/{{owner}}/{{repo}}/actions/runs/4242/attempts/1/jobs?per_page=100")
 [ ! -f {root}/rerun.accepted ] || exit 97
 kind=jobs ;;
 "repos/{{owner}}/{{repo}}/actions/runs/4242/attempts/2/jobs?per_page=100")
 [ -f {root}/rerun.accepted ] || exit 97
 kind=jobs ;;
 *) exit 97 ;;
 esac
 printf '%s\n' "$kind" >> {root}/gh.$kind
 n=$(( $(/usr/bin/wc -l < {root}/gh.$kind) ))
 if [ "$kind" = action ]; then
  if [ -f {root}/rerun.accepted ]; then n=2; else n=1; fi
 fi
 /usr/bin/sed "s/{H}/$head/g" {root}/$kind.json.$n ;;
run:view)
 [ "$#" = 4 ] && [ "$3" = 4242 ] && [ "$4" = --log-failed ] || exit 97
 /bin/cat {root}/runlog.out
 /bin/cat {root}/runlog.err >&2
 exit "$(/bin/cat {root}/runlog.code)" ;;
*) exit 97 ;;
esac"#,
        held=hold(c, false), root=quote(&c.root), calls=quote(&c.root.join("gh.calls")), views=quote(&c.root.join("gh.views"))));
        for n in 1..=5 {
            put(
                c,
                &format!("view.json.{n}"),
                if n == 5 {
                    include_str!("fixtures/pr-view-13-merged.json")
                } else {
                    include_str!("fixtures/pr-view-13-open-made.json")
                },
            );
        }
        put(c, "runlog.out", "");
        put(c, "runlog.err", "");
        put(c, "runlog.code", "0");
    }
    fn pr(c: &Case, n: usize, refusal: Option<&str>) {
        put(
            c,
            &format!("pr.out.{n}"),
            "shipcraft: waiting for GitHub shipcraft/ci and suite at 68d2538 (up to 1800 s)\n",
        );
        put(c, &format!("pr.err.{n}"), refusal.unwrap_or(""));
        put(
            c,
            &format!("pr.code.{n}"),
            if refusal.is_some() { "1" } else { "0" },
        );
    }
    fn statuses(c: &Case, n: usize, ci: Option<&str>, review: bool, description: &str) {
        let mut value: Value =
            serde_json::from_str(include_str!("fixtures/status-68d2538-success.json")).unwrap();
        let original = value["statuses"].as_array().unwrap().clone();
        let mut rows = vec![];
        if let Some(ci) = ci {
            let mut row = original[0].clone();
            row["state"] = json!(ci);
            row["description"] = json!(description);
            rows.push(row);
        }
        if review {
            rows.push(original[1].clone());
        }
        value["total_count"] = json!(rows.len());
        value["statuses"] = json!(rows);
        put(c, &format!("status.json.{n}"), &value.to_string());
    }
    fn checks(c: &Case, n: usize, states: &[(&str, Option<&str>)], url: &str) {
        let rows: Vec<Value> = states.iter().map(|(state, conclusion)| json!({
        "id":301,"name":"suite","status":state,"conclusion":conclusion,"details_url":url,"html_url":url
    })).collect();
        put(
            c,
            &format!("checks.json.{n}"),
            &json!({"total_count":rows.len(),"check_runs":rows}).to_string(),
        );
    }
    fn actions(c: &Case) {
        put(c,"action.json.1",&json!({"id":4242,"run_attempt":1,"status":"completed","conclusion":"failure","head_sha":H}).to_string());
        let jobs = vec![
            json!({"name":"test-macos","status":"completed","conclusion":"cancelled","runner_id":0,"steps":[],"created_at":"2026-12-15T16:18:00Z","completed_at":"2026-12-15T16:18:15Z"}),
            json!({"name":"suite","status":"completed","conclusion":"failure","runner_id":10,"steps":[{"name":"Set up job","conclusion":"success","status":"completed"}],"created_at":"2026-12-15T16:18:15Z","completed_at":"2026-12-15T16:18:20Z"}),
        ];
        put(
            c,
            "jobs.json.1",
            &json!({"total_count":jobs.len(),"jobs":jobs}).to_string(),
        );
    }
    pub(super) fn setup(c: &Case) {
        prepare(c, RECHECK, None);
        pr(c, 1, Some(SUITE_REFUSAL));
        statuses(c, 1, Some("success"), false, "GitHub Actions (re-check)");
        checks(c, 1, &[("completed", Some("failure"))], CHECK_URL);
        actions(c);
    }
}

fn hold(c: &Case, ignore_term: bool) -> String {
    format!(
        "{}printf '%s\\n' \"$$\" > {}\nexec /bin/sleep 300\n",
        if ignore_term { "trap '' TERM\n" } else { "" },
        quote(&c.root.join("held.ready"))
    )
}

fn kill(c: &Case, args: &[&str]) -> bool {
    c.clean_command(Path::new("/bin/kill"), &c.project)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

// The held fake shares this group. Clean it even after shipmaster has exited,
// including when a RED assertion panics; never signal the test runner's group.
struct Guard<'a> {
    c: &'a Case,
    child: Child,
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        kill(
            self.c,
            &["-s", "KILL", "--", &format!("-{}", self.child.id())],
        );
        let _ = self.child.wait();
    }
}

fn interrupted(mode: &str, signal: &str, bound: u64, stays_alive: bool) {
    let c = Case::new(&format!("160-{mode}-{signal}"));
    if mode == "rerun" {
        rerun::setup(&c);
    } else {
        prepare(&c, mode);
    }
    let mut cmd = command(&c, if mode == "rerun" { "901" } else { "002" });
    let mut guard = Guard {
        c: &c,
        child: cmd
            .stdout(fs::File::create(c.root.join("stdout")).unwrap())
            .stderr(fs::File::create(c.root.join("stderr")).unwrap())
            .process_group(0)
            .spawn()
            .unwrap(),
    };
    let ready_deadline = Instant::now() + Duration::from_secs(30);
    let held = loop {
        if let Some(pid) = fs::read_to_string(c.root.join("held.ready"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|pid| *pid > 1)
        {
            break pid;
        }
        assert!(
            guard.child.try_wait().unwrap().is_none() && Instant::now() < ready_deadline,
            "held call not reached; stdout: {}; stderr: {}",
            fs::read_to_string(c.root.join("stdout")).unwrap(),
            fs::read_to_string(c.root.join("stderr")).unwrap()
        );
        thread::sleep(Duration::from_millis(10));
    };
    let sent = Instant::now();
    assert!(kill(&c, &["-s", signal, &guard.child.id().to_string()]));
    let status = loop {
        if let Some(status) = guard.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            sent.elapsed() < Duration::from_secs(bound),
            "exit exceeded {bound} s"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert!(
        sent.elapsed() < Duration::from_secs(bound),
        "exit exceeded {bound} s"
    );
    assert_eq!(status.code(), Some(if signal == "INT" { 130 } else { 143 }));
    thread::sleep(Duration::from_millis(500));
    let alive = kill(&c, &["-0", &held.to_string()]);
    if stays_alive {
        assert!(
            alive,
            "the long-class shipcraft pr must keep running after the exit"
        );
    } else {
        assert!(
            !alive,
            "the process shipmaster run started is still running after it exited"
        );
    }
}

#[test]
fn sigterm_stops_the_gh_pr_read_after_shipcraft_pr() {
    interrupted("first", "TERM", 3, false);
}
#[test]
fn sigint_stops_the_gh_pr_read_after_shipcraft_pr() {
    interrupted("first", "INT", 3, false);
}
#[test]
fn sigterm_stops_the_gh_commit_status_read() {
    interrupted("api", "TERM", 3, false);
}
#[test]
fn sigterm_stops_the_merge_wait_gh_read() {
    interrupted("merge", "TERM", 3, false);
}
#[test]
fn sigint_stops_the_merge_wait_gh_read() {
    interrupted("merge", "INT", 3, false);
}
#[test]
fn a_gh_that_ignores_sigterm_is_killed_before_the_exit() {
    interrupted("ignore", "TERM", 6, false);
}
#[test]
fn sigterm_stops_a_held_shipcraft_status() {
    interrupted("status", "TERM", 3, false);
}
#[test] // Passing control: a long-class call has no cancel.
fn sigterm_leaves_shipcraft_pr_running_and_exits_at_once() {
    interrupted("pr", "TERM", 3, true);
}
#[test]
fn sigterm_stops_the_gh_run_rerun_of_a_lost_job() {
    interrupted("rerun", "TERM", 3, false);
}
