//! `shipmaster-app`: ADR-012's application layer, what every entry point shares. Today it builds
//! the `shipmaster-status`, `shipmaster-pending`, `shipmaster-error` and `shipmaster-answer` documents and holds the
//! pending evidence reader (item 080), checks the safety rules of `orq run`, `orq queue`
//! and `orq answer` (`rules`, item 093), and holds the read use cases `status`, `pending`,
//! `answer` and `report` with their wiring (`read`) and the `shipmaster-report` document (item
//! 094), the `run` use case with its run state and run handle (`run`, item 095), the
//! `queue` use case (`queue`, item 097), and the re-exports of the core names the entry
//! points use (item 097). It never reads argv, prints or exits.
#![forbid(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro,
    reason = "the application layer returns values; only an entry point writes (ADR-012)"
)]
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

pub mod close;
mod evidence;
pub mod item;
pub mod json;
pub mod queue;
pub mod read;

pub mod rules;
pub mod run;

// The core names an entry point uses, so `entry` depends on `app` and `support` only
// (ADR-012's Blueprint change, item 097).
pub use shipmaster_core::{
    PendingChoice, QueueStop, Refusal, RefusalCode, RunEvent, merge_wait_minutes, refusal_arg,
};

pub mod watch;

pub mod find;
pub mod wait;
