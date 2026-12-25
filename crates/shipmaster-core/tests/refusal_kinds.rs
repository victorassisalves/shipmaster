//! Item 093: typed refusal codes preserve the existing metadata contract.
include!("../../shipmaster-cli/tests/fixtures/me.rs");

use shipmaster_core::{Refusal, RefusalCode, refusal_code as code};

#[test]
fn every_kind_has_its_frozen_name() {
    let names = [
        code::REFUSED,
        code::ARGUMENT_NOT_UTF8,
        code::QUEUE_FILE_MISSING,
        code::QUEUE_FILE_UNREADABLE,
        code::QUEUE_FILE_INVALID,
        code::QUEUE_FILE_INSIDE_PROJECT,
        code::GIT_MISSING,
        code::GIT_FAILED,
        code::JOURNAL_UNREADABLE,
        code::JOURNAL_MISSING,
        code::REPORT_ITEM_UNKNOWN,
        code::ANSWER_IN_AGENT_SESSION,
        code::ANSWERS_UNUSABLE,
        code::ANSWER_ID_UNKNOWN,
        code::ANSWER_CHOICE_NOT_TAKEN,
        code::ANSWER_NOTE_INVALID,
        code::ANSWER_NOTE_NOT_TAKEN,
        code::ANSWER_CHECKOUT_DIRTY,
        code::ANSWER_NOTE_MISSING,
        code::COMMAND_DEADLINE,
        code::WATCH_PROJECT_UNKNOWN,
        code::EVENTS_UNREADABLE,
        code::PROJECT_NOT_FOUND,
        code::ITEM_FILE_MISSING,
        code::ITEM_FILE_AMBIGUOUS,
        code::ITEM_IN_AGENT_SESSION,
        code::ITEM_ID_TAKEN,
        code::ITEM_WRITE_FAILED,
        code::INSTALLATION_HOME_INVALID,
        code::QUEUE_FILE_NOT_LISTED,
        code::QUEUE_PROJECT_UNKNOWN,
        code::ITEM_NOT_READY,
        code::QUEUE_FILE_CHANGED,
        code::QUEUE_WRITE_FAILED,
        code::INSTALLATION_QUEUE_MISSING,
        code::PROJECT_IN_OTHER_QUEUE,
        code::QUEUE_FILE_IMPORTED,
    ];
    assert_eq!(RefusalCode::ALL.len(), 37);
    assert_eq!(
        RefusalCode::ALL
            .iter()
            .map(|k| k.as_str())
            .collect::<Vec<_>>(),
        names
    );
    let unique = RefusalCode::ALL
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), names.len());
    for k in RefusalCode::ALL {
        assert_eq!(k.to_string(), k.as_str());
    }
}

#[test]
fn a_name_reads_back_its_kind() {
    for &kind in RefusalCode::ALL {
        assert_eq!(RefusalCode::from_name(kind.as_str()), Some(kind));
    }
    for name in [
        "usage",
        "",
        "Refused",
        "refused ",
        " refused",
        "no_such_code",
    ] {
        assert_eq!(RefusalCode::from_name(name), None, "{name:?}");
    }
}

fn refusals() -> [Refusal; 2] {
    [
        Refusal::new(me!(), "w", "y", "n"),
        Refusal::verbatim("git refused: x\nWhy: y\nNext: n").unwrap(),
    ]
}

#[test]
fn a_refusal_is_refused_until_a_site_gives_a_kind() {
    for bare in refusals() {
        assert_eq!(bare.kind(), RefusalCode::Refused);
        assert_eq!(bare.code(), code::REFUSED);
    }
}

#[test]
fn with_kind_sets_the_code_and_nothing_else() {
    for bare in refusals() {
        let bare = bare.with_arg("file", "q.toml");
        let coded = bare.clone().with_kind(RefusalCode::GitFailed);
        assert_eq!(coded.kind(), RefusalCode::GitFailed);
        assert_eq!(coded.code(), code::GIT_FAILED);
        assert_ne!(coded, bare);
        assert_eq!(
            (
                coded.by(),
                coded.what(),
                coded.why(),
                coded.next(),
                coded.text(),
                coded.to_string(),
                coded.args()
            ),
            (
                bare.by(),
                bare.what(),
                bare.why(),
                bare.next(),
                bare.text(),
                bare.to_string(),
                bare.args()
            )
        );
        let named = coded.with_arg("file", "r.toml");
        assert_eq!(named.kind(), RefusalCode::GitFailed);
        assert_eq!(
            named.clone().with_kind(RefusalCode::Refused).kind(),
            RefusalCode::Refused
        );
        assert_eq!(named.with_kind(RefusalCode::Refused).code(), code::REFUSED);
    }
}

#[test]
fn with_code_takes_a_known_name_only() {
    for bare in refusals() {
        assert_eq!(
            bare.clone().with_code("queue_file_invalid").kind(),
            RefusalCode::QueueFileInvalid
        );
        for unknown in ["no_such_code", "usage", ""] {
            assert_eq!(bare.clone().with_code(unknown), bare);
            let coded = bare.clone().with_kind(RefusalCode::GitFailed);
            assert_eq!(coded.clone().with_code(unknown), coded);
        }
        assert_eq!(
            bare.with_kind(RefusalCode::GitFailed)
                .with_code("queue_file_invalid")
                .kind(),
            RefusalCode::QueueFileInvalid
        );
    }
}
