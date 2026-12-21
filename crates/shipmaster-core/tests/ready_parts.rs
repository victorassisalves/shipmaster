use shipmaster_core::*;
use std::{sync::mpsc, thread, time::Duration};

#[test]
fn every_part_names_its_owner_and_the_field_that_fills_it() {
    use ReadyGap::*;
    let rows = [
        (Unread, None),
        (TitleMissing, Some("title")),
        (TitleTooLong, Some("title")),
        (TitleIsId, Some("title")),
        (ReadyGap::Lane, None),
        (Area, None),
        (Section, Some("problem")),
        (Problem, Some("problem")),
        (Signal, Some("success_signal")),
        (Process, None),
        (Criteria, Some("criteria")),
        (CriteriaNumbering, Some("criteria")),
        (Choices, None),
        (FrozenInterface, None),
        (Placeholders, None),
        (Gate, None),
        (GateAnchor, None),
        (GateResult, None),
        (GateLines, None),
        (LinesOver, None),
        (GateCases, None),
        (CasesOver, None),
        (Adversarial, None),
    ];
    assert_eq!(ReadyGap::ALL, rows.map(|r| r.0));
    for (gap, field) in rows {
        assert_eq!(gap.field(), field, "{gap:?}");
    }
    for (owner, code) in [
        (GapOwner::Owner, "owner"),
        (GapOwner::Pm, "pm"),
        (GapOwner::Prep, "prep"),
    ] {
        assert_eq!(owner.code(), code);
    }
}

fn timed(numbers: Vec<String>) -> ReadyCard {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let spec = ItemSpec::new("103", "Judge numbers", Lane::Behavior, Some("x"))
            .with_card(DiscoveryCard::new(true, true, true, numbers.len() as u32))
            .with_ready_facts(ReadyFacts {
                criteria_numbers: numbers,
                ..ReadyFacts::default()
            });
        let _ = tx.send(ReadyCard::judge(&spec, ReadyLimits::default()));
    });
    rx.recv_timeout(Duration::from_secs(5))
        .expect("criterion-number judge must finish in five seconds")
}
#[test]
fn criterion_numbers_are_judged_in_linear_time() {
    let distinct = timed((1..=200_000).map(|n| n.to_string()).collect());
    assert_eq!(distinct.gap_text(ReadyGap::CriteriaNumbering), None);
    let repeated = timed(
        (1..=100_000)
            .chain((1..=100_000).rev())
            .map(|n| n.to_string())
            .collect(),
    );
    let expected = format!(
        "criterion numbers appear twice under ## Acceptance criteria: {}",
        (1..=100_000)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert_eq!(
        repeated.gap_text(ReadyGap::CriteriaNumbering),
        Some(expected.as_str())
    );
    let short = timed(
        ["9b", "2", "9", "9", "2", "9b", "9b", "10"]
            .map(String::from)
            .into(),
    );
    assert_eq!(
        short.gap_text(ReadyGap::CriteriaNumbering),
        Some("criterion numbers appear twice under ## Acceptance criteria: 9b, 2, 9")
    );
}
