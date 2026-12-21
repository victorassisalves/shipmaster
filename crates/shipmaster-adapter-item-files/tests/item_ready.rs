use shipmaster_adapter_item_files::ItemFiles;
use shipmaster_core::*;
use std::{fs, path::Path};
const P: &str = "docs/items/item-900-t.md";
const PROCESS: &str = "- Process: one commit.\n";
const CHOICE: &str = "- choice 1: one reader.\n";
const INTERFACE: &str = "## Frozen interface\nfn run();\n";
const GATE: &str = "## Pre-RED gate\n- Anchor: 2dcf887\n- Result: passed\n- Cases: 22\n- Product lines: 565\n- Adversarial check: ABC1234\n";
const E: &str = concat!(
    "# Item 900: A person sees the gaps\nLane: behavior\nArea: card, item-files\n",
    "## Discovery card\n- Problem: missing parts.\n- Success signal: all parts counted.\n",
    "- Process: one commit.\n- Source: design | https://e.com/a\n",
    "- choice 1: one reader.\n## Frozen interface\nfn run();\n",
    "## Acceptance criteria\n1. Ordinary.\n9b. Boundary.\n",
    "## Pre-RED gate\n- Anchor: 2dcf887\n- Result: passed\n- Cases: 22\n",
    "- Product lines: 565\n- Adversarial check: ABC1234\n"
);
fn files() -> ItemFiles {
    let root = Path::new("/nonexistent-item-102-ready-reader");
    assert!(!root.exists());
    ItemFiles::new(root)
}
fn load(text: &str) -> ItemSpec {
    files().load_text(P, text).unwrap()
}
fn card(text: &str) -> ReadyCard {
    ReadyCard::judge(&load(text), ReadyLimits::default())
}
fn good_facts() -> ReadyFacts {
    ReadyFacts {
        title_prefix: true,
        lane_line: true,
        area_names: true,
        process: true,
        criteria_numbers: vec!["1".into(), "9b".into()],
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
        source: Some(CardSource {
            url: "https://e.com/a".into(),
            label: Some("design".into()),
        }),
    }
}
#[test]
fn a_whole_file_gives_every_fact() {
    for text in [E.to_owned(), E.replace('\n', "\r\n")] {
        let s = load(&text);
        assert_eq!(s.ready_facts(), &good_facts());
        assert_eq!(s.title(), "A person sees the gaps");
        assert_eq!(s.lane(), Lane::Behavior);
        assert_eq!(s.interface(), Some("fn run();"));
        assert_eq!(s.areas(), &Areas::named(&["card", "item-files"]));
        assert!(s.card().complete());
        assert!(card(&text).complete());
    }
}
#[test]
fn the_header_lines_count_only_in_their_own_form_and_place() {
    for title in [
        "# A person sees the gaps",
        "# Item 901: Other",
        "# Item 900:",
        "# item 900: Lower",
    ] {
        let text = E.replacen("# Item 900: A person sees the gaps", title, 1);
        let s = load(&text);
        assert!(!s.ready_facts().title_prefix);
        assert_eq!(s.title(), title.strip_prefix("# ").unwrap());
        assert_eq!(card(&text).gaps(), [ReadyGap::TitleMissing]);
    }
    for line in [
        "",
        "```\nLane: behavior\n```\n",
        "## Other\nLane: behavior\n",
    ] {
        let s = load(&E.replace("Lane: behavior\n", line));
        assert!(!s.ready_facts().lane_line);
    }
    for line in ["", "Area:\n", "Area: , ,\n", "```\nArea: card\n```\n"] {
        let s = load(&E.replace("Area: card, item-files\n", line));
        assert!(!s.ready_facts().area_names);
    }
    let s = load(&E.replace("Area: card, item-files", "Area: *"));
    assert!(s.ready_facts().area_names);
    assert!(s.ready_facts().lane_line);
    assert!(s.ready_facts().title_prefix);
}
#[test]
fn the_process_bullet_needs_text() {
    for (bullet, expected) in [
        ("- Process: one commit.\n", true),
        ("- Process, in short: one commit.\n", true),
        ("- Process:\n\tOne commit.\n", true),
        ("- Process:\n- Process: one commit.\n", true),
        ("", false),
        ("- Process:\n", false),
        ("- Process: ...\n", false),
        ("- Processes: one commit.\n", false),
        ("- Process:\n\n  One commit.\n", false),
        ("- Process:\n```\nx\n```\n  One commit.\n", false),
        ("```\n- Process: one commit.\n```\n", false),
    ] {
        assert_eq!(
            load(&E.replace(PROCESS, bullet)).ready_facts().process,
            expected,
            "{bullet}"
        );
    }
    let text = E.replace(PROCESS, "") + "## Other\n- Process: one commit.\n";
    assert!(!load(&text).ready_facts().process);
}
#[test]
fn a_source_is_a_url_with_an_optional_label() {
    for (bullet, url, label) in [
        ("- Source: https://e.com/a\n", Some("https://e.com/a"), None),
        ("- Source:  a | b |  c \n", Some("c"), Some("a | b")),
        ("- Source:  | page-12\n", Some("page-12"), None),
        ("- Source: one\n- Source: two\n", Some("one"), None),
        ("- Source:\n- Source: two\n", Some("two"), None),
        ("- Source: label | \n", None, None),
        ("- Source:\n", None, None),
        ("- Sources: a\n", None, None),
        ("```\n- Source: a\n```\n", None, None),
    ] {
        let text = E.replace("- Source: design | https://e.com/a\n", bullet);
        assert_eq!(
            load(&text).ready_facts().source,
            url.map(|u| CardSource {
                url: u.into(),
                label: label.map(String::from)
            }),
            "{bullet}"
        );
        assert!(card(&text).complete());
    }
    let text =
        E.replace("- Source: design | https://e.com/a\n", "") + "## Other\n- Source: other\n";
    assert_eq!(load(&text).ready_facts().source, None);
    assert!(card(&text).complete());
}
#[test]
fn criteria_numbers_are_read_as_written_over_the_whole_section() {
    let text=E.replace("1. Ordinary.\n9b. Boundary.\n",
        "### A\n1. a\n9. b\n```\n9. fenced\n```\n### B\n9. c\n9b. d\n10ab. no\n  9b. no\n## Other\n## Acceptance criteria\n1. f\n");
    let s = load(&text);
    assert_eq!(s.ready_facts().criteria_numbers, ["1", "9", "9", "9b"]);
    assert_eq!(s.card().criteria(), 4);
    assert_eq!(card(&text).gaps(), [ReadyGap::CriteriaNumbering]);
}
#[test]
fn choices_are_a_numbered_section_or_bullets() {
    for (choice, expected) in [
        ("- choice 12: x\n", true),
        ("- choice 3b: x\n", true),
        ("## Choices\n1. One reader.\n", true),
        ("## Choices made\n### A\n2. One reader.\n", true),
        ("", false),
        ("- choice 1:\n", false),
        ("- choice 1: ...\n", false),
        ("- choice: x\n", false),
        ("- choice one: x\n", false),
        ("- choice 1 x\n", false),
        ("- choice 1. y: x\n", false),
        ("  - choice 1: x\n", false),
        ("```\n- choice 1: x\n```\n", false),
        ("## Choices\n", false),
        ("## Choice\n1. x\n", false),
        ("## Choices\n## Other\n1. x\n", false),
    ] {
        assert_eq!(
            load(&E.replace(CHOICE, choice)).ready_facts().choices,
            expected,
            "{choice}"
        );
    }
}
#[test]
fn the_frozen_interface_is_the_one_the_sessions_get() {
    for (section, expected) in [
        ("", None),
        ("## Frozen interface\n \t\n", Some("")),
        (INTERFACE, Some("fn run();")),
        ("## Frozen interfaces\nfn run();\n", Some("fn run();")),
    ] {
        let text = E.replace(INTERFACE, section);
        let s = load(&text);
        assert_eq!(s.interface(), expected);
        assert_eq!(
            card(&text).gaps().contains(&ReadyGap::FrozenInterface),
            expected.is_none_or(|x| x.trim().is_empty())
        );
    }
}
#[test]
fn fill_markers_are_counted_outside_code() {
    for (line, count) in [
        ("<fill: the rows>", 1),
        ("<fill:> and <fill:a<fill:b>", 2),
        ("<fill: x\n>", 0),
        ("<FILL: x> < fill: x> <fill x>", 0),
        ("`<fill: x>` and <fill: y>", 1),
        ("```\n<fill: x>\n```", 0),
        ("## <fill: heading>", 1),
    ] {
        let text = format!("{E}\n{line}\n");
        assert_eq!(load(&text).ready_facts().fill_markers, count, "{line}");
    }
}
#[test]
fn a_gate_record_is_read_in_any_order_beside_other_text() {
    let text = E.replace(
        GATE,
        concat!(
            "## Pre-RED gate (2026-12-17)\nprose\n- Cases: 22\n",
            "```\n- Cases: 99\n```\n  - Anchor: ignored\n- Adversarial check: ABC1234\n",
            "- Product lines: 007\n- Result: PASSED\n- Anchor: 2dcf887\n"
        ),
    );
    let mut expected = good_facts();
    expected.gate.product_lines = Some(7);
    assert_eq!(load(&text).ready_facts(), &expected);
    assert!(card(&text).complete());
    let hash = "aB".repeat(32);
    let text = E.replace("2dcf887", &hash);
    assert_eq!(
        load(&text).ready_facts().gate.anchor.as_deref(),
        Some(hash.as_str())
    );
    for heading in ["## Pre-RED gate", "## Pre-RED gate (2026-12-17)"] {
        assert!(
            load(&E.replace("## Pre-RED gate", heading))
                .ready_facts()
                .gate_section
        );
    }
    for section in [
        "",
        "## Pre-RED gates\n",
        "## Pre-red gate\n",
        "## Pre-RED gate\n",
    ] {
        let s = load(&E.replace(GATE, section));
        assert_eq!(s.ready_facts().gate_section, section == "## Pre-RED gate\n");
        assert_eq!(s.ready_facts().gate, GateRecord::default());
    }
}
#[test]
fn a_gate_line_in_another_form_or_written_twice_is_not_read() {
    for (old, new, gap) in [
        (
            "- Anchor: 2dcf887",
            "- Anchor: 2dcf88",
            ReadyGap::GateAnchor,
        ),
        (
            "- Anchor: 2dcf887",
            "- Anchor: 2dcf88g",
            ReadyGap::GateAnchor,
        ),
        (
            "- Anchor: 2dcf887",
            "- Anchor: main at 2dcf887",
            ReadyGap::GateAnchor,
        ),
        (
            "- Anchor: 2dcf887",
            "- Anchor: 2dcf887\n- Anchor: abc1234",
            ReadyGap::GateAnchor,
        ),
        (
            "- Result: passed",
            "- Result: passed, twice",
            ReadyGap::GateResult,
        ),
        ("- Result: passed", "- Result:", ReadyGap::GateResult),
        (
            "- Result: passed",
            "- Result: failed\n- Result: passed",
            ReadyGap::GateResult,
        ),
        ("- Cases: 22", "- Cases: +15", ReadyGap::GateCases),
        ("- Cases: 22", "- Cases: about 15", ReadyGap::GateCases),
        (
            "- Cases: 22",
            "- Cases: 15\n- Cases: 30",
            ReadyGap::GateCases,
        ),
        (
            "- Product lines: 565",
            "- Product lines: 1,000",
            ReadyGap::GateLines,
        ),
        (
            "- Product lines: 565",
            "- Product lines: 4294967296",
            ReadyGap::GateLines,
        ),
        (
            "- Product lines: 565",
            "- Product lines: -1",
            ReadyGap::GateLines,
        ),
        (
            "- Adversarial check: ABC1234",
            "- Adversarial check: passed",
            ReadyGap::Adversarial,
        ),
    ] {
        let text = E.replace(old, new);
        assert_eq!(card(&text).gaps(), [gap], "{new}");
    }
    let text = format!("{E}## Pre-RED gate\n- Cases: 22\n");
    assert_eq!(card(&text).gaps(), [ReadyGap::GateCases]);
    let text = E.replace(PROCESS, "") + "## Discovery card\n- Process: one commit.\n";
    assert!(!load(&text).ready_facts().process);
    for n in [64, 65] {
        let text = E.replace("2dcf887", &"f".repeat(n));
        assert_eq!(load(&text).ready_facts().gate.anchor.is_some(), n == 64);
    }
}
#[test]
fn both_loaders_agree_and_refuse_the_same_files() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("item-102-{}-{stamp}", std::process::id()));
    fs::create_dir_all(root.join("docs/items")).unwrap();
    fs::write(root.join(P), E).unwrap();
    let disk = ItemFiles::new(&root).load("900");
    let memory = files().load_text(P, E);
    let mut refused = Vec::new();
    for (text, detail) in [
        ("## Body\n", "no `# ` title line"),
        (
            "# T\nLane: other\n",
            "lane `other` is neither behavior nor mechanical",
        ),
        (
            "# T\nArea: a\nArea: b\n",
            "line 3: a second `Area:` line (the first is line 2)",
        ),
    ] {
        fs::write(root.join(P), text).unwrap();
        refused.push((
            ItemFiles::new(&root).load("900"),
            files().load_text(P, text),
            detail,
        ));
    }
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(disk, memory);
    for (a, b, detail) in refused {
        assert_eq!(a, b);
        assert_eq!(
            a,
            Err(ItemError::Unreadable {
                path: P.into(),
                detail: detail.into()
            })
        );
    }
    assert_eq!(disk.unwrap().ready_facts().gate.cases, Some(22));
}
#[test]
fn every_item_file_of_this_repository_is_judged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let items = ItemFiles::new(&root);
    let mut count = 0;
    for entry in fs::read_dir(root.join("docs/items")).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if !path.is_file() || path.extension().is_none_or(|x| x != "md") {
            continue;
        }
        let relative = format!("docs/items/{}", entry.file_name().to_str().unwrap());
        let s = items.load(&relative).unwrap();
        count += 1;
        assert!(s.ready_facts().title_prefix, "{relative}");
        let c = ReadyCard::judge(&s, ReadyLimits::default());
        let shared = c
            .gaps()
            .iter()
            .filter(|g| {
                matches!(
                    g,
                    ReadyGap::Unread
                        | ReadyGap::Section
                        | ReadyGap::Problem
                        | ReadyGap::Signal
                        | ReadyGap::Criteria
                )
            })
            .map(|g| g.code())
            .collect::<Vec<_>>();
        assert_eq!(
            shared,
            s.card().gaps().iter().map(|g| g.name()).collect::<Vec<_>>(),
            "{relative}"
        );
    }
    assert!(count >= 100, "read {count} files");
}
