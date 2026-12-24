//! Item 162: each real clock reads the test poll cap in its own process.
use shipmaster_adapter_journal::SystemClock;
use shipmaster_app::run::RunClock;
use shipmaster_core::Clock;
use shipmaster_platform::Cancel;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn check_sleeps(values: &[Option<&str>], asked_ms: u64, min_ms: u64, max_ms: u64, cancel: bool) {
    let mut children = Vec::new();
    for clock in if cancel { &['r'][..] } else { &['s', 'r'][..] } {
        for value in values {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", "child_sleeps_once", "--nocapture"])
                .env("ORQ_162_CLOCK", clock.to_string())
                .env("ORQ_162_ASKED_MS", asked_ms.to_string())
                .env("ORQ_162_MIN_MS", min_ms.to_string())
                .env("ORQ_162_MAX_MS", max_ms.to_string())
                .env("ORQ_162_CANCEL", if cancel { "yes" } else { "no" })
                .env_remove("SHIPMASTER_POLL_MS")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if let Some(value) = value {
                command.env("SHIPMASTER_POLL_MS", value);
            }
            children.push((*clock, *value, command.spawn().unwrap()));
        }
    }
    // Reap every child before asserting, including when several cases fail at RED.
    let outputs: Vec<_> = children
        .into_iter()
        .map(|(clock, value, child)| (clock, value, child.wait_with_output().unwrap()))
        .collect();
    let failures: Vec<_> = outputs
        .iter()
        .filter(|(_, _, out)| {
            !out.status.success()
                || !out.stderr.is_empty()
                || !String::from_utf8_lossy(&out.stdout).contains("1 passed")
        })
        .collect();
    assert!(failures.is_empty(), "clock child failures: {failures:#?}");
}

#[test]
fn child_sleeps_once() {
    let Ok(clock) = std::env::var("ORQ_162_CLOCK") else {
        return;
    };
    let duration = |key| Duration::from_millis(std::env::var(key).unwrap().parse::<u64>().unwrap());
    let asked = duration("ORQ_162_ASKED_MS");
    let cancel = Cancel::new();
    let start = Instant::now();
    let canceller = (std::env::var("ORQ_162_CANCEL").unwrap() == "yes").then(|| {
        let token = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            token.cancel();
        })
    });
    match clock.as_str() {
        "s" => SystemClock.sleep(asked),
        "r" => RunClock::new(cancel).sleep(asked),
        _ => panic!("unknown clock {clock}"),
    }
    let elapsed = start.elapsed();
    if let Some(canceller) = canceller {
        canceller.join().unwrap();
    }
    let min = duration("ORQ_162_MIN_MS");
    let max = duration("ORQ_162_MAX_MS");
    assert!(
        elapsed >= min && elapsed < max,
        "clock {clock}, cap {:?}, asked {asked:?}: slept {elapsed:?}, expected {min:?} <= sleep < {max:?}",
        std::env::var_os("SHIPMASTER_POLL_MS")
    );
}

#[test]
fn a_long_sleep_ends_at_the_cap() {
    std::thread::scope(|scope| {
        let checks: Vec<_> = ["250", "400"]
            .into_iter()
            .map(|cap| {
                scope.spawn(move || {
                    check_sleeps(&[Some(cap)], 5_000, cap.parse().unwrap(), 2_000, false);
                })
            })
            .collect();
        let results: Vec<_> = checks.into_iter().map(|check| check.join()).collect();
        assert!(results.iter().all(Result::is_ok), "a cap check failed");
    });
}

#[test]
fn a_sleep_under_the_cap_keeps_its_length() {
    check_sleeps(&[Some("60000")], 600, 600, 20_000, false);
}

#[test]
fn unset_or_not_a_number_from_250_changes_nothing() {
    check_sleeps(
        &[
            None,
            Some(""),
            Some("0"),
            Some("249"),
            Some("-250"),
            Some("+250"),
            Some("250.5"),
            Some(" 250"),
            Some("250 "),
            Some("250ms"),
            Some("２５０"),
            Some("18446744073709551616"),
        ],
        600,
        600,
        20_000,
        false,
    );
}

#[test]
fn a_capped_run_clock_still_wakes_on_the_cancel() {
    check_sleeps(&[Some("10000")], 30_000, 100, 5_000, true);
}
