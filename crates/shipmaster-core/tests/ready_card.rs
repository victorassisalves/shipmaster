use ReadyGap::*;
use shipmaster_core::Lane;
use shipmaster_core::*;

fn facts() -> ReadyFacts {
    ReadyFacts {
        title_prefix: true,
        lane_line: true,
        area_names: true,
        process: true,
        criteria_numbers: vec!["1".into()],
        choices: true,
        fill_markers: 0,
        gate_section: true,
        gate: GateRecord {
            anchor: Some("2dcf887".into()),
            result: Some("passed".into()),
            cases: Some(22),
            product_lines: Some(565),
            adversarial: Some("ABC1234".into()),
        },
        source: None,
    }
}
fn spec(lane: shipmaster_core::Lane, title: &str, f: ReadyFacts) -> ItemSpec {
    ItemSpec::new("102", title, lane, Some("fn run();"))
        .with_card(DiscoveryCard::new(true, true, true, 1))
        .with_ready_facts(f)
}
fn judge(s: &ItemSpec) -> ReadyCard {
    ReadyCard::judge(s, ReadyLimits::default())
}
fn check(s: &ItemSpec, gaps: &[ReadyGap], texts: &[&str]) {
    let c = judge(s);
    assert_eq!(c.gaps(), gaps, "{s:?}");
    assert_eq!(c.complete(), gaps.is_empty());
    assert_eq!(c.text(), texts.join(", "));
    for (&gap, &text) in gaps.iter().zip(texts) {
        assert_eq!(c.gap_text(gap), Some(text));
    }
    for gap in ReadyGap::ALL {
        if !gaps.contains(gap) {
            assert_eq!(c.gap_text(*gap), None);
        }
    }
}
#[test]
fn every_gap_has_its_code_its_owner_and_its_lane() {
    use GapOwner::*;
    let rows = [
        (Unread, "unread", Prep, false),
        (TitleMissing, "title_missing", Owner, false),
        (TitleTooLong, "title_too_long", Owner, false),
        (TitleIsId, "title_is_id", Owner, false),
        (ReadyGap::Lane, "lane", Prep, false),
        (Area, "area", Prep, false),
        (Section, "section", Owner, false),
        (Problem, "problem", Owner, false),
        (Signal, "signal", Owner, false),
        (Process, "process", Prep, false),
        (Criteria, "criteria", Pm, false),
        (CriteriaNumbering, "criteria_numbering", Pm, false),
        (Choices, "choices", Prep, true),
        (FrozenInterface, "frozen_interface", Prep, true),
        (Placeholders, "placeholders", Prep, false),
        (Gate, "gate", Prep, false),
        (GateAnchor, "gate_anchor", Prep, false),
        (GateResult, "gate_result", Prep, false),
        (GateLines, "gate_lines", Prep, false),
        (LinesOver, "lines_over", Prep, false),
        (GateCases, "gate_cases", Prep, true),
        (CasesOver, "cases_over", Prep, true),
        (Adversarial, "adversarial", Prep, true),
    ];
    assert_eq!(ReadyGap::ALL, rows.map(|r| r.0));
    for (g, c, o, b) in rows {
        assert_eq!((g.code(), g.owner(), g.behavior_only()), (c, o, b));
    }
}
#[test]
fn a_card_with_every_part_of_its_lane_is_complete() {
    check(
        &spec(Lane::Behavior, "Read the ready card", facts()),
        &[],
        &[],
    );
    let mut f = facts();
    f.choices = false;
    f.gate.cases = None;
    f.gate.adversarial = None;
    let s = ItemSpec::new("102", "Edit the wording", Lane::Mechanical, None)
        .with_card(DiscoveryCard::new(true, true, true, 1))
        .with_ready_facts(f);
    check(&s, &[], &[]);
}
#[test]
fn each_missing_part_is_one_gap_with_its_text() {
    let rows: &[(ReadyGap, &str)] = &[
        (TitleMissing, "no # Item <id>: <title> first line"),
        (ReadyGap::Lane, "no Lane: behavior or Lane: mechanical line"),
        (Area, "no Area: line with a name"),
        (
            Process,
            "no Process bullet with text under ## Discovery card",
        ),
        (
            Choices,
            "no numbered line under ## Choices and no - choice <n>: bullet",
        ),
        (
            Placeholders,
            "3 <fill:...> markers left\n<fill: what goes here>",
        ),
        (Gate, "no ## Pre-RED gate section"),
        (
            GateAnchor,
            "no single - Anchor: <commit> line under ## Pre-RED gate",
        ),
        (
            GateResult,
            "no single - Result: passed line under ## Pre-RED gate",
        ),
        (
            GateLines,
            "no single - Product lines: <n> line under ## Pre-RED gate",
        ),
        (
            GateCases,
            "no single - Cases: <n> line under ## Pre-RED gate",
        ),
        (
            Adversarial,
            "no single - Adversarial check: <commit> line under ## Pre-RED gate",
        ),
    ];
    for &(gap, text) in rows {
        let mut f = facts();
        match gap {
            TitleMissing => f.title_prefix = false,
            ReadyGap::Lane => f.lane_line = false,
            Area => f.area_names = false,
            Process => f.process = false,
            Choices => f.choices = false,
            Placeholders => f.fill_markers = 3,
            Gate => f.gate_section = false,
            GateAnchor => f.gate.anchor = None,
            GateResult => f.gate.result = Some("failed".into()),
            GateLines => f.gate.product_lines = None,
            GateCases => f.gate.cases = None,
            Adversarial => f.gate.adversarial = None,
            _ => panic!("unexpected row"),
        }
        check(
            &spec(Lane::Behavior, "Read a card", f.clone()),
            &[gap],
            &[text],
        );
        if gap.behavior_only() {
            check(&spec(Lane::Mechanical, "Read a card", f), &[], &[]);
        }
    }
    for interface in [None, Some(" \t\n")] {
        let s = ItemSpec::new("102", "Read a card", Lane::Behavior, interface)
            .with_card(DiscoveryCard::new(true, true, true, 1))
            .with_ready_facts(facts());
        check(
            &s,
            &[FrozenInterface],
            &["no ## Frozen interface section with text"],
        );
        let s = ItemSpec::new("102", "Read a card", Lane::Mechanical, interface)
            .with_card(DiscoveryCard::new(true, true, true, 1))
            .with_ready_facts(facts());
        check(&s, &[], &[]);
    }
}
#[test]
fn a_title_has_at_most_sixty_characters() {
    for ch in ['a', 'é', '🦀'] {
        for n in [60, 61] {
            let title = ch.to_string().repeat(n);
            let s = spec(Lane::Behavior, &format!("  {title}  "), facts());
            if n == 60 {
                check(&s, &[], &[]);
            } else {
                check(
                    &s,
                    &[TitleTooLong],
                    &["the title has 61 characters, over 60"],
                );
            }
        }
    }
}
#[test]
fn a_title_that_only_repeats_the_id_is_a_gap() {
    for (id, title, bad) in [
        ("102", "102", true),
        ("102", "#102.", true),
        ("102", "Item 102", true),
        ("102", "ITEM: 102!", true),
        ("102", "orq-102", true),
        ("102", "Shipcraft-Orchestrator-102", true),
        ("a_1", "Item A_1", true),
        ("102", "Fix 102", false),
        ("102", "102 cards", false),
        ("102", "orq-1102", false),
        ("102", "Item 103", false),
        ("102", "Item", false),
    ] {
        let s = ItemSpec::new(id, title, Lane::Behavior, Some("x"))
            .with_card(DiscoveryCard::new(true, true, true, 1))
            .with_ready_facts(facts());
        if bad {
            check(&s, &[TitleIsId], &["the title only repeats the item's id"]);
        } else {
            check(&s, &[], &[]);
        }
    }
}
#[test]
fn the_discovery_card_keeps_its_gaps_and_their_texts() {
    for card in [
        DiscoveryCard::new(false, false, false, 0),
        DiscoveryCard::new(true, false, true, 1),
        DiscoveryCard::new(true, true, false, 1),
        DiscoveryCard::new(true, false, false, 0),
        DiscoveryCard::new(true, true, true, 0),
    ] {
        let s = spec(Lane::Behavior, "Read a card", facts()).with_card(card.clone());
        let c = judge(&s);
        assert_eq!(
            c.gaps().iter().map(|g| g.code()).collect::<Vec<_>>(),
            card.gaps().iter().map(|g| g.name()).collect::<Vec<_>>()
        );
        assert_eq!(c.text(), card.text());
    }
}
#[test]
fn a_number_written_twice_is_named_once() {
    for (numbers, expected) in [
        (vec!["9", "9b"], None),
        (
            vec!["9b", "2", "9", "9", "2", "9b", "9b"],
            Some("criterion numbers appear twice under ## Acceptance criteria: 9b, 2, 9"),
        ),
    ] {
        let mut f = facts();
        f.criteria_numbers = numbers.into_iter().map(String::from).collect();
        let s = spec(Lane::Behavior, "Read a card", f);
        if let Some(t) = expected {
            check(&s, &[CriteriaNumbering], &[t]);
        } else {
            check(&s, &[], &[]);
        }
    }
}
#[test]
fn the_limits_hold_exactly_at_their_edges() {
    let limits = ReadyLimits::default();
    assert_eq!(
        limits,
        ReadyLimits {
            title: 60,
            cases: 24,
            lines: 1000,
            overrun_percent: 136
        }
    );
    for (cases, lines, gaps, texts) in [
        (24, 735, vec![], vec![]),
        (
            25,
            736,
            vec![LinesOver, CasesOver],
            vec![
                "736 product lines x 1.36 = 1000.96, over 1000; split the item",
                "25 cases, over 24; split the item",
            ],
        ),
    ] {
        let mut f = facts();
        f.gate.cases = Some(cases);
        f.gate.product_lines = Some(lines);
        check(&spec(Lane::Behavior, "Read a card", f), &gaps, &texts);
    }
    let mut f = facts();
    f.gate.cases = Some(25);
    check(&spec(Lane::Mechanical, "Read a card", f), &[], &[]);
    assert_eq!(
        limits.weighted_hundredths(u32::MAX),
        u64::from(u32::MAX) * 136
    );
    let max = ReadyLimits {
        title: u32::MAX,
        cases: u32::MAX,
        lines: u32::MAX,
        overrun_percent: u32::MAX,
    };
    assert_eq!(
        max.weighted_hundredths(u32::MAX),
        u64::from(u32::MAX) * u64::from(u32::MAX)
    );
    let custom = ReadyLimits {
        title: 4,
        cases: 2,
        lines: 3,
        overrun_percent: 150,
    };
    let mut f = facts();
    f.gate.cases = Some(2);
    f.gate.product_lines = Some(2);
    assert!(ReadyCard::judge(&spec(Lane::Behavior, "Read", f.clone()), custom).complete());
    f.gate.cases = Some(3);
    f.gate.product_lines = Some(3);
    let c = ReadyCard::judge(&spec(Lane::Behavior, "Reads", f), custom);
    assert_eq!(c.gaps(), [TitleTooLong, LinesOver, CasesOver]);
    assert_eq!(
        c.text(),
        "the title has 5 characters, over 4, 3 product lines x 1.50 = 4.50, over 3; split the item, 3 cases, over 2; split the item"
    );
}
#[test]
fn a_spec_built_without_the_reader_is_never_complete() {
    let s = ItemSpec::new("102", "Read a card", Lane::Behavior, None);
    assert_eq!(s.ready_facts(), &ReadyFacts::default());
    let c = judge(&s);
    assert_eq!(
        c.gaps(),
        [
            TitleMissing,
            ReadyGap::Lane,
            Area,
            Section,
            Process,
            Criteria,
            Choices,
            FrozenInterface,
            Gate,
            GateAnchor,
            GateResult,
            GateLines,
            GateCases,
            Adversarial
        ]
    );
    for &g in c.gaps() {
        assert!(!c.gap_text(g).unwrap().is_empty());
    }
    assert_eq!(
        c.text(),
        c.gaps()
            .iter()
            .map(|g| c.gap_text(*g).unwrap())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let before = s
        .with_path("docs/items/item-102-t.md")
        .with_areas(Areas::named(&["card"]));
    let after = before.clone().with_ready_facts(facts());
    assert_eq!(after.ready_facts(), &facts());
    assert_eq!(
        (
            after.id(),
            after.title(),
            after.lane(),
            after.interface(),
            after.path(),
            after.areas(),
            after.card(),
            after.shipped_fix()
        ),
        (
            before.id(),
            before.title(),
            before.lane(),
            before.interface(),
            before.path(),
            before.areas(),
            before.card(),
            before.shipped_fix()
        )
    );
}
#[test]
fn an_unread_card_hides_every_other_fact() {
    let c = ReadyCard::unread();
    assert_eq!(c.gaps(), [Unread]);
    assert!(!c.complete());
    assert_eq!(c.text(), "the item file cannot be read");
    assert_eq!(c.gap_text(Unread), Some("the item file cannot be read"));
    assert_eq!(c.gap_text(Gate), None);
    for f in [facts(), ReadyFacts::default()] {
        let s = spec(Lane::Behavior, "102", f).with_card(DiscoveryCard::unread());
        assert_eq!(judge(&s), c);
    }
}
