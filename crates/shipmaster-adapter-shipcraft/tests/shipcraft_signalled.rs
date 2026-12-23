#![cfg(unix)]
#[allow(dead_code)]
#[path = "fixtures/run_support.rs"]
mod support;
use shipmaster_adapter_shipcraft::{SIGNAL_GRACE, ShipcraftCli};
use shipmaster_core::*;
use shipmaster_platform::Cancel;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use support::*;

const GAP: Duration = Duration::from_millis(200);
const REFUSAL: &str = "shipcraft refused: x\nWhy: y\nNext: z";

struct ChildPid(PathBuf);
impl ChildPid {
    fn get(&self) -> u32 {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(s) = fs::read_to_string(&self.0)
                && let Ok(pid) = s.trim().parse::<u32>()
            {
                assert!(pid > 1);
                return pid;
            }
            assert!(Instant::now() < until, "fake never wrote its pid");
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for ChildPid {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = Command::new("/bin/kill")
                .args(["-s", "KILL", &self.get().to_string()])
                .status();
        }
    }
}
fn call(sc: &ShipcraftCli, what: &str) -> Result<(), ToolError> {
    match what {
        "shipcraft red" => sc.red().map(|_| ()),
        "shipcraft red --fix" => sc
            .red_fix(&ShippedFix::new(
                ReleaseTag::parse("shipcraft-orchestrator-v0.43.0"),
                ReportedAt::parse("2026-12-15T00:36-03:00"),
            ))
            .map(|_| ()),
        "shipcraft red --redo" => sc.redo().map(|_| ()),
        "shipcraft pr" => sc.pr("title", "body"),
        "shipcraft check" => sc.check().map(|_| ()),
        _ => panic!("unknown call {what}"),
    }
}
// None means no run cancel; zero means set it before signalling the running child.
fn signalled(
    what: &'static str,
    signal: &str,
    cancel_after: Option<Duration>,
    catches: bool,
) -> (Result<(), ToolError>, Duration) {
    let c = Case::new("159-signalled");
    let pid = ChildPid(c.root.join("child.pid"));
    let tmp = c.root.join("bodies");
    fs::create_dir(&tmp).unwrap();
    let (preamble, body) = if catches {
        (
            String::from(
                "trap 'printf \"%s\\n\" \"shipcraft refused: x\" \"Why: y\" \"Next: z\" >&2; exit 1' INT\n",
            ),
            "while :; do /bin/sleep 0.05; done",
        )
    } else {
        (String::new(), "exec /bin/sleep 30")
    };
    let fake = c.script(
        "shipcraft",
        &format!("{preamble}echo $$ > {}\n{body}\n", quote(&pid.0)),
    );
    let cancel = Cancel::new();
    let sc = ShipcraftCli::with_program(&c.project, &fake)
        .with_temp_dir(&tmp)
        .with_cancel(cancel.clone());
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = call(&sc, what);
        let _ = tx.send((result, Instant::now()));
    });
    let child = pid.get();
    if cancel_after == Some(Duration::ZERO) {
        cancel.cancel();
    }
    let started = Instant::now();
    assert!(
        Command::new("/bin/kill")
            .args(["-s", signal, &child.to_string()])
            .status()
            .unwrap()
            .success()
    );
    if let Some(delay) = cancel_after.filter(|d| !d.is_zero()) {
        thread::sleep(delay);
        cancel.cancel();
    }
    let (result, ended) = rx
        .recv_timeout(SIGNAL_GRACE + Duration::from_secs(3))
        .expect("call did not return");
    worker.join().unwrap();
    fs::remove_file(&pid.0).unwrap(); // The worker has reaped the child; no live pid to clean up.
    (result, ended.duration_since(started))
}
fn cancelled(what: &str) -> Result<(), ToolError> {
    Err(ToolError::Cancelled {
        what: what.into(),
        detail: "cancelled".into(),
    })
}
fn failed() -> Result<(), ToolError> {
    Err(ToolError::Failed {
        what: "shipcraft red".into(),
        detail: "ended by a signal; stderr: ".into(),
    })
}

#[test]
fn each_long_class_call_whose_child_a_signal_ended_returns_cancelled_once_the_cancel_comes() {
    assert_eq!(SIGNAL_GRACE, Duration::from_secs(2));
    let mut wrong = vec![];
    for what in [
        "shipcraft red",
        "shipcraft red --fix",
        "shipcraft red --redo",
        "shipcraft pr",
        "shipcraft check",
    ] {
        for signal in ["INT", "TERM", "HUP"] {
            let (result, elapsed) = signalled(what, signal, Some(GAP), false);
            if result != cancelled(what) {
                wrong.push(format!("{what}, SIG{signal}: {result:?}, {elapsed:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
#[test]
fn a_child_ended_by_a_signal_after_the_cancel_returns_cancelled_at_once() {
    let (result, elapsed) = signalled("shipcraft red", "INT", Some(Duration::ZERO), false);
    assert_eq!(result, cancelled("shipcraft red"));
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}
#[test]
fn a_child_ended_by_a_signal_the_run_never_gets_is_still_a_failure() {
    let (result, elapsed) = signalled("shipcraft red", "INT", None, false);
    assert_eq!(result, failed());
    assert!(
        elapsed < SIGNAL_GRACE + Duration::from_secs(3),
        "{elapsed:?}"
    );
}
#[test]
fn a_child_ended_by_sigkill_is_read_at_once() {
    let (result, elapsed) = signalled("shipcraft red", "KILL", Some(GAP), false);
    assert_eq!(result, failed());
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}
#[test]
fn a_child_that_exits_1_after_the_signal_is_read_at_once() {
    let (result, elapsed) = signalled("shipcraft red", "INT", Some(GAP), true);
    assert_eq!(
        result,
        Err(ToolError::Refused(Refusal::verbatim(REFUSAL).unwrap()))
    );
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}
