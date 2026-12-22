#![allow(dead_code, unused_imports)]
//! Item 052: discovery card planning.
use AttemptResult as AR;
use EntryState::{CanStart, Done, Running};
use PersonReason as PR;
use Phase::{Fix, Green, Red};
use WaitReason as WR;
use shipmaster_core::*;

const F: EntryState = CanStart(StartKind::Fresh);
const R: EntryState = CanStart(StartKind::Resume);
fn a(names: &[&str]) -> Areas {
    Areas::named(names)
}
fn w() -> Areas {
    Areas::whole()
}
fn now(p: &str, i: &str) -> QueueEntry {
    QueueEntry::new(p, i, QueueList::Now)
}
fn next(p: &str, i: &str) -> QueueEntry {
    QueueEntry::new(p, i, QueueList::Next)
}
fn later(p: &str, i: &str) -> QueueEntry {
    QueueEntry::new(p, i, QueueList::Later)
}
fn pr(p: &str, n: u32) -> QueueProject {
    QueueProject::new(p, n)
}
fn item(i: &str, names: &[&str]) -> ItemFacts {
    ItemFacts::new(i).with_areas(a(names))
}
fn kept(i: &str, names: &[&str], rows: &[JournalRow]) -> ItemFacts {
    item(i, names).with_worktree().with_branch().with_rows(rows)
}
fn facts(p: &str, items: Vec<ItemFacts>) -> ProjectFacts {
    items
        .into_iter()
        .fold(ProjectFacts::new(p), ProjectFacts::with_item)
}
fn s(i: &str, phase: Phase, n: u32) -> JournalRow {
    JournalRow::Start(AttemptStart::new(
        AttemptKey::new(i, phase, n),
        &Role {
            agent: "codex".into(),
            model: None,
            effort: None,
        },
        Timestamp::from_unix_millis(1),
        "none",
    ))
}
fn e(i: &str, phase: Phase, n: u32, result: AR) -> JournalRow {
    JournalRow::End(AttemptEnd::new(
        AttemptKey::new(i, phase, n),
        Timestamp::from_unix_millis(2),
        result,
    ))
}
fn red_ok(i: &str) -> Vec<JournalRow> {
    vec![s(i, Red, 1), e(i, Red, 1, AR::Ok)]
}
fn fresh(p: &str, i: &str, areas: Areas) -> QueueStart {
    QueueStart::new(p, i, StartKind::Fresh, areas)
}
fn resume(p: &str, i: &str, areas: Areas) -> QueueStart {
    QueueStart::new(p, i, StartKind::Resume, areas)
}
fn here(start: QueueStart, alive: bool) -> StartedHere {
    StartedHere::new(start, alive)
}
fn waits(reason: WR) -> EntryState {
    EntryState::Waits(reason)
}
fn person(reason: PR) -> EntryState {
    EntryState::WaitsForPerson(reason)
}
fn held(holder: &str, area: &str) -> EntryState {
    waits(WR::AreaHeld {
        holder: holder.into(),
        area: area.into(),
    })
}
fn pl(used: u32, allowed: u32) -> EntryState {
    waits(WR::ProjectLimit { used, allowed })
}
fn ol(used: u32, allowed: u32) -> EntryState {
    waits(WR::OverallLimit { used, allowed })
}
fn plan(
    entries: &[QueueEntry],
    projects: &[QueueProject],
    fs: &[ProjectFacts],
    limit: u32,
    hs: &[StartedHere],
) -> QueuePlan {
    plan_queue(entries, projects, fs, &QueueLimits::new(limit, 2, 1), hs)
}
fn check(
    plan: &QueuePlan,
    entries: &[QueueEntry],
    states: &[EntryState],
    starts: &[QueueStart],
    progress: &[(&str, &str)],
) {
    assert_eq!(entries.len(), states.len(), "invalid test expectation");
    let expected: Vec<_> = entries
        .iter()
        .cloned()
        .zip(states.iter().cloned())
        .map(|(entry, state)| PlannedEntry::new(entry, state))
        .collect();
    assert_eq!(plan.entries(), expected, "entry states and input order");
    assert_eq!(plan.starts(), starts, "exact starts in decision order");
    let pairs: Vec<_> = progress
        .iter()
        .map(|(p, i)| ((*p).into(), (*i).into()))
        .collect();
    assert_eq!(
        plan.in_progress(),
        pairs,
        "sorted progress before these starts"
    );
}
fn single(f: ItemFacts, want: EntryState, start: Option<QueueStart>, progress: bool) {
    let entries = [now("p", "001")];
    let plan = plan(&entries, &[pr("p", 2)], &[facts("p", vec![f])], 2, &[]);
    check(
        &plan,
        &entries,
        &[want],
        &start.into_iter().collect::<Vec<_>>(),
        if progress { &[("p", "001")] } else { &[] },
    );
}

fn full() -> DiscoveryCard {
    DiscoveryCard::new(true, true, true, 2)
}
fn signal() -> DiscoveryCard {
    DiscoveryCard::new(true, true, false, 2)
}
fn card(gaps: &[DiscoveryGap]) -> EntryState {
    waits(WR::Card { gaps: gaps.into() })
}
#[test] // 10
fn gate_skips_incomplete_without_using_capacity_and_off_preserves_order() {
    let entries = [now("p1", "901"), now("p1", "902"), now("p2", "951")];
    let fs = [
        facts(
            "p1",
            vec![
                item("901", &["a"]).with_card(signal()),
                item("902", &["b"]).with_card(full()),
            ],
        ),
        facts(
            "p2",
            vec![item("951", &["a"]).with_card(DiscoveryCard::new(false, false, false, 0))],
        ),
    ];
    let p = plan(
        &entries,
        &[pr("p1", 2).with_card_gate(), pr("p2", 2)],
        &fs,
        2,
        &[],
    );
    check(
        &p,
        &entries,
        &[card(&[DiscoveryGap::Signal]), F, F],
        &[fresh("p1", "902", a(&["b"])), fresh("p2", "951", a(&["a"]))],
        &[],
    );
    let p = plan(&entries, &[pr("p1", 2), pr("p2", 2)], &fs, 2, &[]);
    check(
        &p,
        &entries,
        &[F, F, ol(2, 2)],
        &[fresh("p1", "901", a(&["a"])), fresh("p1", "902", a(&["b"]))],
        &[],
    );
}
#[test] // 11
fn only_fresh_now_is_gated_and_unrecorded_card_is_unread() {
    let entries = [
        now("p1", "901"),
        now("p1", "902"),
        next("p1", "903"),
        now("p1", "904"),
        now("p1", "905"),
    ];
    let absent = DiscoveryCard::new(false, false, false, 1);
    let fs = [facts(
        "p1",
        vec![
            kept(
                "901",
                &["a"],
                &[s("901", Red, 1), e("901", Red, 1, AR::Interrupted)],
            )
            .with_card(absent.clone()),
            item("902", &["b"]),
            item("903", &["c"]).with_card(absent),
            item("904", &["d"])
                .with_branch()
                .with_rows(&[s("904", Green, 1), e("904", Green, 1, AR::Ok)])
                // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
                .with_merged(),
            item("905", &["e"]).with_rows(&[s("905", Red, 1), e("905", Red, 1, AR::Refused)]),
        ],
    )];
    let p = plan(&entries, &[pr("p1", 5).with_card_gate()], &fs, 5, &[]);
    check(
        &p,
        &entries,
        &[
            R,
            card(&[DiscoveryGap::Unread]),
            waits(WR::NotInNow),
            Done,
            person(PR::Refused(Red)),
        ],
        &[resume("p1", "901", a(&["a"]))],
        &[("p1", "901")],
    );
}
#[test] // 12
fn precedence_no_reservation_and_duplicate_merge_are_fail_closed() {
    let missing = DiscoveryCard::new(true, false, true, 2);
    let entries = [now("p1", "901")];
    let projects = [pr("p1", 1).with_card_gate()];
    let waiting = item("901", &["a"]).with_card(missing.clone());
    let held = item("900", &["a"]).with_item_lock();
    for f in [
        facts("p1", vec![waiting.clone()]).with_stale_base(),
        facts("p1", vec![waiting.clone(), held]),
        facts(
            "p1",
            vec![waiting.clone(), item("900", &["b"]).with_item_lock()],
        ),
    ] {
        let p = plan(&entries, &projects, &[f], 5, &[]);
        assert_eq!(p.entries()[0].state(), &card(&[DiscoveryGap::Problem]));
        assert!(p.starts().is_empty());
    }
    let es = [now("p1", "901"), now("p1", "902")];
    let fs = [facts(
        "p1",
        vec![waiting, item("902", &["a"]).with_card(full())],
    )];
    let p = plan(&es, &projects, &fs, 5, &[]);
    assert_eq!(p.starts(), [fresh("p1", "902", a(&["a"]))]);
    for ps in [
        vec![pr("p1", 2), pr("p1", 2).with_card_gate()],
        vec![pr("p1", 2).with_card_gate(), pr("p1", 2)],
    ] {
        assert_eq!(
            plan(&es, &ps, &fs, 5, &[]).entries()[0].state(),
            &card(&[DiscoveryGap::Problem])
        );
    }
    for reverse in [false, true] {
        for (other, want) in [(Some(signal()), card(&[DiscoveryGap::Signal])), (None, F)] {
            let complete = facts("p1", vec![item("905", &["a"]).with_card(full())]);
            let mut i = item("905", &["a"]);
            if let Some(c) = other {
                i = i.with_card(c);
            }
            let mut fs = vec![complete, facts("p1", vec![i])];
            if reverse {
                fs.reverse();
            }
            let p = plan(&[now("p1", "905")], &projects, &fs, 5, &[]);
            assert_eq!(p.entries()[0].state(), &want);
        }
    }
    // A recorded incomplete card beats a later unrecorded one; started already beats the card.
    let p = plan(
        &entries,
        &projects,
        &[facts("p1", vec![item("901", &["a"]).with_card(missing)])],
        5,
        &[here(fresh("p1", "901", a(&["a"])), false)],
    );
    assert_eq!(p.entries()[0].state(), &waits(WR::StartedAlready));
}
