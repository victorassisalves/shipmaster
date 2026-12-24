//! Item 162: a real wait polls sooner with the same observable result.
#![cfg(unix)]
include!("fixtures/me.rs");
#[path = "fixtures/run_support.rs"]
#[allow(dead_code)]
mod support;
use std::path::Path;
use std::time::{Duration, Instant};
use support::Case;

#[test]
fn wait_reads_again_after_the_cap_and_prints_the_same() {
    let c = Case::new("162-poll-cap");
    c.init();
    c.write(
        "docs/items/item-901-readme-word.md",
        include_str!("fixtures/item-901-readme-word.md"),
    );
    let queue = c.root.join("q.toml");
    std::fs::write(
        &queue,
        format!(
            "[projects.p1]\npath = {}\n[queue]\nlater = [\"p1 901\"]\n",
            serde_json::to_string(&c.project).unwrap()
        ),
    )
    .unwrap();
    let invoke = |cap: Option<&str>| {
        let mut command = c.clean_command(
            Path::new(env!(concat!("CARGO_BIN_EXE_", me!()))),
            &c.project,
        );
        command
            .args(["wait"])
            .arg(&queue)
            .args(["p1", "901"])
            .env("PATH", c.child_path())
            .env_remove("SHIPMASTER_POLL_MS");
        if let Some(cap) = cap {
            command.env("SHIPMASTER_POLL_MS", cap);
        }
        let start = Instant::now();
        let output = command.output().unwrap();
        (output, start.elapsed())
    };
    // The first launch on macOS can take seconds; warm up before measuring.
    let (warmup, _) = invoke(None);
    let (ordinary, ordinary_elapsed) = invoke(None);
    let (capped, capped_elapsed) = invoke(Some("250"));
    assert_eq!(ordinary.status.code(), Some(12), "{ordinary:?}");
    assert!(ordinary.stderr.is_empty(), "{ordinary:?}");
    assert_eq!(warmup.stdout, ordinary.stdout);
    assert_eq!(capped.status.code(), ordinary.status.code());
    assert_eq!(capped.stdout, ordinary.stdout);
    assert_eq!(capped.stderr, ordinary.stderr);
    assert!(
        ordinary_elapsed >= Duration::from_secs(5),
        "uncapped wait returned in {ordinary_elapsed:?}"
    );
    assert!(
        capped_elapsed < Duration::from_secs(5),
        "capped wait returned in {capped_elapsed:?}"
    );
}
