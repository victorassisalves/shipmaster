//! Item 022's pure planner contract. No files, tools, clock, or environment.
use AttemptResult as AR;
use EntryState::{CanStart, Running};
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

#[test] // AC 1: passing control, complete frozen value interface.
fn values_and_area_normalization_control() {
    assert_eq!(a(&["b", "a", "b"]).names(), &["a", "b"]);
    assert_eq!(a(&["A", "a"]).names(), &["A", "a"]);
    assert_eq!(a(&["", "b"]).names(), &["b"]);
    for areas in [a(&[]), a(&[""]), a(&["*", "a"])] {
        assert_eq!(areas, w());
    }
    assert!(w().is_whole());
    assert!(w().names().is_empty());
    assert!(!a(&["a"]).is_whole());
    let limits = QueueLimits::default();
    assert_eq!(limits, QueueLimits::new(2, 2, 1));
    assert_eq!(
        (limits.wip(), limits.sessions(), limits.runners()),
        (2, 2, 1)
    );
    let entry = later("p", "001");
    assert_eq!(
        (entry.project(), entry.item(), entry.list()),
        ("p", "001", QueueList::Later)
    );
    let project = pr("p", 1);
    assert_eq!((project.name(), project.wip()), ("p", 1));
    let start = fresh("p", "001", a(&["x"]));
    assert_eq!(
        (start.project(), start.item(), start.kind(), start.areas()),
        ("p", "001", StartKind::Fresh, &a(&["x"]))
    );
    let child = here(start.clone(), false);
    assert_eq!(child.start(), &start);
    assert!(!child.alive());
    assert_eq!(ItemFacts::new("001").id(), "001");
    assert_eq!(ProjectFacts::new("p").project(), "p");
    let planned = PlannedEntry::new(entry.clone(), F);
    assert_eq!(planned.entry(), &entry);
    assert_eq!(planned.state(), &F);
    let empty = QueuePlan::default();
    assert!(
        empty.entries().is_empty() && empty.starts().is_empty() && empty.in_progress().is_empty()
    );
}

#[test] // AC 2
fn shared_areas_are_symmetric_smallest_and_whole_dominates() {
    assert_eq!(
        a(&["a", "b"]).shared_with(&a(&["c", "b"])),
        Some("b".into())
    );
    assert_eq!(
        a(&["c", "b"]).shared_with(&a(&["a", "b"])),
        Some("b".into())
    );
    assert_eq!(
        a(&["x", "b", "a"]).shared_with(&a(&["b", "a"])),
        Some("a".into())
    );
    assert_eq!(a(&["a"]).shared_with(&a(&["c"])), None);
    assert_eq!(a(&["A"]).shared_with(&a(&["a"])), None);
    for (left, right) in [(w(), a(&["c"])), (a(&["c"]), w()), (w(), w())] {
        assert_eq!(left.shared_with(&right), Some("*".into()));
    }
}

#[test] // AC 3
fn no_entries_other_lists_and_missing_project_facts() {
    assert_eq!(plan(&[], &[pr("p", 2)], &[], 2, &[]), QueuePlan::default());
    let entries = [next("p", "001"), later("p", "002")];
    check(
        &plan(
            &entries,
            &[pr("p", 2)],
            &[facts("p", vec![item("001", &["a"]), item("002", &["b"])])],
            2,
            &[],
        ),
        &entries,
        &[waits(WR::NotInNow), waits(WR::NotInNow)],
        &[],
        &[],
    );
    for entry in [now("p", "001"), next("p", "001")] {
        check(
            &plan(std::slice::from_ref(&entry), &[pr("p", 2)], &[], 2, &[]),
            &[entry],
            &[waits(WR::NoFacts)],
            &[],
            &[],
        );
    }
    let entries = [now("p", "001")];
    check(
        &plan(
            &entries,
            &[pr("p", 2)],
            &[],
            2,
            &[here(fresh("p", "001", a(&["a"])), false)],
        ),
        &entries,
        &[waits(WR::NoFacts)],
        &[],
        &[],
    );
}

#[test] // AC 4
fn project_limit_counts_prior_fresh_starts_and_unknown_items_default_to_whole() {
    let entries = [now("p", "001"), now("p", "002"), now("p", "003")];
    let fs = [facts(
        "p",
        vec![
            item("001", &["a"]),
            item("002", &["b"]),
            item("003", &["c"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 4, &[]),
        &entries,
        &[F, F, pl(2, 2)],
        &[fresh("p", "001", a(&["a"])), fresh("p", "002", a(&["b"]))],
        &[],
    );
    check(
        &plan(&entries, &[pr("p", 1)], &fs, 4, &[]),
        &entries,
        &[F, pl(1, 1), pl(1, 1)],
        &[fresh("p", "001", a(&["a"]))],
        &[],
    );
    check(
        &plan(&entries, &[pr("p", 2)], &[facts("p", vec![])], 4, &[]),
        &entries,
        &[F, held("001", "*"), held("001", "*")],
        &[fresh("p", "001", w())],
        &[],
    );
}

fn two_projects() -> (Vec<QueueEntry>, Vec<QueueProject>, Vec<ProjectFacts>) {
    (
        vec![
            now("p", "001"),
            now("q", "001"),
            now("p", "002"),
            now("q", "002"),
        ],
        vec![pr("p", 2), pr("q", 2)],
        vec![
            facts("p", vec![item("001", &["a"]), item("002", &["b"])]),
            facts("q", vec![item("001", &["a"]), item("002", &["b"])]),
        ],
    )
}
#[test] // AC 5a
fn overall_limit_spans_projects_but_area_names_do_not() {
    let (entries, projects, fs) = two_projects();
    check(
        &plan(&entries, &projects, &fs, 2, &[]),
        &entries,
        &[F, F, ol(2, 2), ol(2, 2)],
        &[fresh("p", "001", a(&["a"])), fresh("q", "001", a(&["a"]))],
        &[],
    );
}
#[test] // AC 5b
fn unlisted_items_count_and_project_reason_precedes_overall() {
    let entries = [now("p", "001"), now("p", "002")];
    let fs = [
        facts("p", vec![item("001", &["a"]), item("002", &["b"])]),
        facts(
            "q",
            vec![
                ItemFacts::new("007")
                    .with_worktree()
                    .with_branch()
                    .with_run_lock(),
            ],
        ),
    ];
    for (limit, reason) in [(1, pl(1, 1)), (2, ol(2, 2))] {
        check(
            &plan(&entries, &[pr("p", limit), pr("q", 2)], &fs, 2, &[]),
            &entries,
            &[F, reason],
            &[fresh("p", "001", a(&["a"]))],
            &[("q", "007")],
        );
    }
}
fn area_items() -> Vec<ItemFacts> {
    vec![
        item("001", &["a", "x"]),
        item("002", &["x"]),
        item("003", &["c"]),
    ]
}
#[test] // AC 6a
fn shared_area_wait_does_not_stop_later_disjoint_item() {
    let entries = [now("p", "001"), now("p", "002"), now("p", "003")];
    check(
        &plan(&entries, &[pr("p", 2)], &[facts("p", area_items())], 2, &[]),
        &entries,
        &[F, held("001", "x"), F],
        &[
            fresh("p", "001", a(&["a", "x"])),
            fresh("p", "003", a(&["c"])),
        ],
        &[],
    );
}
#[test] // AC 6b
fn area_reason_precedes_limit_and_is_scoped_to_project() {
    let entries = [now("p", "001"), now("q", "001"), now("p", "002")];
    let fs = [
        facts("p", vec![item("001", &["x"]), item("002", &["x"])]),
        facts("q", vec![item("001", &["x"])]),
    ];
    check(
        &plan(&entries, &[pr("p", 1), pr("q", 2)], &fs, 4, &[]),
        &entries,
        &[F, F, held("001", "x")],
        &[fresh("p", "001", a(&["x"])), fresh("q", "001", a(&["x"]))],
        &[],
    );
}
#[test] // AC 7
fn whole_project_blocks_named_areas_in_either_start_order() {
    let fs = [facts("p", vec![item("001", &[]), item("002", &["b"])])];
    for (ids, want) in [
        (["001", "002"], fresh("p", "001", w())),
        (["002", "001"], fresh("p", "002", a(&["b"]))),
    ] {
        let entries = ids.map(|i| now("p", i));
        check(
            &plan(&entries, &[pr("p", 2)], &fs, 2, &[]),
            &entries,
            &[F, held(ids[0], "*")],
            &[want],
            &[],
        );
    }
}
#[test] // AC 8a
fn hand_run_without_recorded_areas_holds_whole_project() {
    let entries = [now("p", "001"), now("q", "001")];
    let fs = [
        facts(
            "p",
            vec![
                item("005", &["b"])
                    .with_worktree()
                    .with_branch()
                    .with_run_lock(),
                item("001", &["a"]),
            ],
        ),
        facts("q", vec![item("001", &["a"])]),
    ];
    check(
        &plan(&entries, &[pr("p", 2), pr("q", 2)], &fs, 4, &[]),
        &entries,
        &[held("005", "*"), F],
        &[fresh("q", "001", a(&["a"]))],
        &[("p", "005")],
    );
}
#[test] // AC 8b
fn running_holder_keeps_recorded_areas_when_declaration_changes() {
    let entries = [now("p", "001"), now("p", "002")];
    let fs = [facts(
        "p",
        vec![
            item("005", &["b"])
                .with_worktree()
                .with_branch()
                .with_item_lock()
                .with_recorded_areas(a(&["a"])),
            item("001", &["a"]),
            item("002", &["b"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 3)], &fs, 4, &[]),
        &entries,
        &[held("005", "a"), F],
        &[fresh("p", "002", a(&["b"]))],
        &[("p", "005")],
    );
}
#[test] // AC 9a
fn running_old_layout_ignores_recorded_areas_and_counts_once() {
    let entries = [now("p", "002")];
    let fs = [facts(
        "p",
        vec![
            ItemFacts::new("009")
                .with_old_layout()
                .with_branch()
                .with_item_lock()
                .with_recorded_areas(a(&["z"])),
            item("002", &["b"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 2, &[]),
        &entries,
        &[held("009", "*")],
        &[],
        &[("p", "009")],
    );
}
#[test] // AC 9b
fn stopped_old_layout_waits_for_person_and_blocks_fresh_and_resume() {
    let old = item("009", &["z"])
        .with_old_layout()
        .with_branch()
        .with_rows(&red_ok("009"));
    let entries = [now("p", "009"), now("p", "002")];
    check(
        &plan(
            &entries,
            &[pr("p", 2)],
            &[facts("p", vec![old.clone(), item("002", &["y"])])],
            2,
            &[],
        ),
        &entries,
        &[person(PR::OldLayout), held("009", "*")],
        &[],
        &[("p", "009")],
    );
    let entries = [now("p", "003")];
    check(
        &plan(
            &entries,
            &[pr("p", 2)],
            &[facts(
                "p",
                vec![
                    old,
                    item("002", &["y"]),
                    kept("003", &["c"], &red_ok("003")),
                ],
            )],
            2,
            &[],
        ),
        &entries,
        &[held("009", "*")],
        &[],
        &[("p", "003"), ("p", "009")],
    );
}
fn holder_items() -> Vec<ItemFacts> {
    vec![
        item("007", &[])
            .with_worktree()
            .with_branch()
            .with_item_lock()
            .with_recorded_areas(a(&["m", "n"])),
        item("004", &[])
            .with_worktree()
            .with_branch()
            .with_item_lock()
            .with_recorded_areas(a(&["n"])),
        item("006", &["n", "m"]),
        item("003", &["m"]),
        item("010", &["q"]),
        item("002", &["q"]),
    ]
}
#[test] // AC 10
fn holder_is_smallest_conflicting_id_including_prior_plan_starts() {
    let entries = [
        now("p", "006"),
        now("p", "003"),
        now("p", "010"),
        now("p", "002"),
    ];
    check(
        &plan(
            &entries,
            &[pr("p", 9)],
            &[facts("p", holder_items())],
            9,
            &[],
        ),
        &entries,
        &[held("004", "n"), held("007", "m"), F, held("010", "q")],
        &[fresh("p", "010", a(&["q"]))],
        &[("p", "004"), ("p", "007")],
    );
}
#[test] // AC 11
fn branch_without_checkout_is_done_only_after_ok_green_or_fix() {
    let entries = [now("p", "004"), later("p", "004"), now("p", "001")];
    let fs = [facts(
        "p",
        vec![
            item("004", &[])
                .with_branch()
                .with_rows(&[s("004", Green, 1), e("004", Green, 1, AR::Ok)]),
            item("001", &["a"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 1)], &fs, 1, &[]),
        &entries,
        // Item 158 (E40): an `ok` end with a branch and no worktree is not done without a merge.
        &[person(PR::OkEnd(Green)), person(PR::OkEnd(Green)), F],
        &[fresh("p", "001", a(&["a"]))],
        &[],
    );
    let entries = [now("p", "005"), now("p", "006"), now("p", "008")];
    let fs = [facts(
        "p",
        vec![
            item("005", &["e"]).with_branch(),
            item("006", &["f"]).with_branch().with_rows(&red_ok("006")),
            item("008", &["h"])
                .with_branch()
                .with_rows(&[s("008", Fix, 1), e("008", Fix, 1, AR::Ok)]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 2, &[]),
        &entries,
        &[
            person(PR::BranchExists),
            person(PR::BranchExists),
            person(PR::OkEnd(Fix)),
        ],
        &[],
        &[],
    );
}
#[test] // AC 12
fn last_failed_refused_or_wrong_test_end_requires_person_before_other_gates() {
    for (result, reason) in [
        (AR::Refused, PR::Refused(Red)),
        (AR::Failed, PR::Failed(Red)),
        (AR::WrongTest, PR::WrongTest(Red)),
    ] {
        single(
            item("001", &["a"]).with_rows(&[s("001", Red, 1), e("001", Red, 1, result)]),
            person(reason),
            None,
            false,
        );
    }
    let entries = [next("p", "001")];
    let fs = [facts(
        "p",
        vec![kept(
            "001",
            &["a"],
            &[
                s("001", Red, 1),
                e("001", Red, 1, AR::Ok),
                s("001", Green, 1),
                e("001", Green, 1, AR::Failed),
            ],
        )],
    )];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 2, &[]),
        &entries,
        &[person(PR::Failed(Green))],
        &[],
        &[("p", "001")],
    );
    single(
        kept(
            "001",
            &["a"],
            &[
                s("001", Red, 1),
                e("001", Red, 1, AR::Refused),
                s("001", Red, 2),
                e("001", Red, 2, AR::Ok),
            ],
        ),
        R,
        Some(resume("p", "001", a(&["a"]))),
        true,
    );
    single(
        item("001", &["a"])
            .with_branch()
            .with_rows(&[s("001", Red, 1), e("001", Red, 1, AR::Refused)]),
        person(PR::Refused(Red)),
        None,
        false,
    );
}
#[test] // AC 13a
fn kept_worktree_resumes_after_red_ok_open_start_or_one_interrupt() {
    for rows in [
        red_ok("001"),
        vec![s("001", Red, 1)],
        vec![
            s("001", Red, 1),
            e("001", Red, 1, AR::Ok),
            s("001", Green, 1),
            e("001", Green, 1, AR::Interrupted),
        ],
        vec![
            s("001", Green, 1),
            e("001", Green, 1, AR::Interrupted),
            s("001", Green, 2),
        ],
    ] {
        single(
            kept("001", &["a"], &rows),
            R,
            Some(resume("p", "001", a(&["a"]))),
            true,
        );
    }
}
#[test] // AC 13b
fn journal_rows_are_filtered_by_item_and_replaced_not_appended() {
    let mut rows = red_ok("001");
    rows.extend([s("002", Green, 1), e("002", Green, 1, AR::Failed)]);
    single(
        kept("001", &["a"], &rows),
        R,
        Some(resume("p", "001", a(&["a"]))),
        true,
    );
    for rows in [
        vec![],
        vec![s("002", Green, 1), e("002", Green, 1, AR::Failed)],
    ] {
        single(kept("001", &["a"], &rows), person(PR::NoRows), None, true);
    }
    single(
        kept("001", &["a"], &red_ok("001")).with_rows(&[]),
        person(PR::NoRows),
        None,
        true,
    );
}
fn two_interrupts() -> Vec<JournalRow> {
    vec![
        s("001", Green, 1),
        e("001", Green, 1, AR::Interrupted),
        s("001", Green, 2),
        e("001", Green, 2, AR::Interrupted),
    ]
}
#[test] // AC 14a
fn two_recent_phase_interrupts_block_even_a_later_open_start() {
    let rows = two_interrupts();
    single(
        kept("001", &["a"], &rows),
        person(PR::TwoInterrupts(Green)),
        None,
        true,
    );
    let mut open = rows;
    open.push(s("001", Green, 3));
    single(
        kept("001", &["a"], &open),
        person(PR::TwoInterrupts(Green)),
        None,
        true,
    );
}
#[test] // AC 14b
fn interrupt_count_uses_only_two_most_recent_ends_of_last_phase() {
    for rows in [
        vec![
            s("001", Green, 1),
            e("001", Green, 1, AR::Interrupted),
            s("001", Fix, 1),
            e("001", Fix, 1, AR::Interrupted),
        ],
        vec![
            s("001", Fix, 1),
            e("001", Fix, 1, AR::Ok),
            s("001", Fix, 2),
            e("001", Fix, 2, AR::Interrupted),
        ],
        vec![
            s("001", Green, 1),
            e("001", Green, 1, AR::Interrupted),
            s("001", Fix, 1),
        ],
        vec![
            s("001", Fix, 1),
            e("001", Fix, 1, AR::Interrupted),
            s("001", Fix, 2),
            e("001", Fix, 2, AR::Ok),
            s("001", Fix, 3),
            e("001", Fix, 3, AR::Interrupted),
        ],
    ] {
        single(
            kept("001", &["a"], &rows),
            R,
            Some(resume("p", "001", a(&["a"]))),
            true,
        );
    }
}
#[test] // AC 15
fn ok_after_red_requires_person_but_removed_checkout_can_start_fresh_otherwise() {
    for phase in [Green, Fix] {
        let rows = [s("001", phase, 1), e("001", phase, 1, AR::Ok)];
        single(
            kept("001", &["a"], &rows),
            person(PR::OkEnd(phase)),
            None,
            true,
        );
        single(
            item("001", &["a"]).with_rows(&rows),
            person(PR::OkEnd(phase)),
            None,
            false,
        );
    }
    for rows in [two_interrupts(), vec![s("001", Red, 1)], red_ok("001")] {
        single(
            item("001", &["a"]).with_rows(&rows),
            F,
            Some(fresh("p", "001", a(&["a"]))),
            false,
        );
    }
}
#[test] // AC 16a
fn either_lock_is_running_and_counts_without_needing_a_worktree() {
    let entries = [
        now("p", "001"),
        now("p", "002"),
        now("p", "003"),
        now("p", "004"),
    ];
    let fs = [facts(
        "p",
        vec![
            item("001", &[])
                .with_item_lock()
                .with_recorded_areas(a(&["a"])),
            item("002", &["b"]),
            item("003", &["c"]),
            kept("004", &["d"], &red_ok("004"))
                .with_run_lock()
                .with_recorded_areas(a(&["d"])),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 3)], &fs, 4, &[]),
        &entries,
        &[Running, F, pl(3, 3), Running],
        &[fresh("p", "002", a(&["b"]))],
        &[("p", "001"), ("p", "004")],
    );
}
#[test] // AC 16b
fn running_precedes_person_done_missing_facts_and_list() {
    single(
        item("001", &["a"])
            .with_branch()
            .with_item_lock()
            .with_rows(&[s("001", Red, 1), e("001", Red, 1, AR::Refused)]),
        Running,
        None,
        true,
    );
    single(
        item("001", &["a"])
            .with_branch()
            .with_run_lock()
            .with_rows(&[s("001", Green, 1), e("001", Green, 1, AR::Ok)]),
        Running,
        None,
        true,
    );
    let entries = [later("p", "002")];
    check(
        &plan(
            &entries,
            &[pr("p", 2)],
            &[],
            2,
            &[here(fresh("p", "002", a(&["b"])), true)],
        ),
        &entries,
        &[Running],
        &[],
        &[("p", "002")],
    );
}
#[test] // AC 17a
fn live_child_counts_before_worktree_and_is_not_double_counted_with_lock() {
    let entries = [now("p", "001"), now("p", "002"), now("p", "003")];
    let hs = [here(fresh("p", "001", a(&["a"])), true)];
    for add_lock in [false, true] {
        let mut items = vec![item("002", &["b"]), item("003", &["c"])];
        if add_lock {
            items.insert(
                0,
                item("001", &["a"])
                    .with_item_lock()
                    .with_recorded_areas(a(&["a"])),
            );
        }
        check(
            &plan(&entries, &[pr("p", 2)], &[facts("p", items)], 2, &hs),
            &entries,
            &[Running, F, pl(2, 2)],
            &[fresh("p", "002", a(&["b"]))],
            &[("p", "001")],
        );
    }
}
#[test] // AC 17b
fn live_child_areas_join_with_fact_holdings_without_narrowing_whole() {
    let entries = [now("p", "002"), now("p", "003")];
    let hs = [here(fresh("p", "001", a(&["a"])), true)];
    let fs = [facts("p", vec![item("002", &["a"]), item("003", &["b"])])];
    check(
        &plan(&entries, &[pr("p", 3)], &fs, 3, &hs),
        &entries,
        &[held("001", "a"), F],
        &[fresh("p", "003", a(&["b"]))],
        &[("p", "001")],
    );
    let fs = [facts(
        "p",
        vec![
            item("001", &["a"]).with_item_lock(),
            item("002", &["a"]),
            item("003", &["b"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 3)], &fs, 3, &hs),
        &entries,
        &[held("001", "*"), held("001", "*")],
        &[],
        &[("p", "001")],
    );
}
#[test] // AC 18
fn ended_child_is_never_restarted_and_earlier_reasons_still_win() {
    let hs = [here(fresh("p", "001", a(&["a"])), false)];
    let entries = [now("p", "001")];
    for (items, want, progress) in [
        (vec![], waits(WR::StartedAlready), vec![]),
        (
            vec![kept("001", &["a"], &red_ok("001"))],
            waits(WR::StartedAlready),
            vec![("p", "001")],
        ),
        (
            vec![kept(
                "001",
                &["a"],
                &[s("001", Red, 1), e("001", Red, 1, AR::Refused)],
            )],
            person(PR::Refused(Red)),
            vec![("p", "001")],
        ),
    ] {
        check(
            &plan(&entries, &[pr("p", 2)], &[facts("p", items)], 2, &hs),
            &entries,
            &[want],
            &[],
            &progress,
        );
    }
    let entries = [next("p", "001")];
    check(
        &plan(&entries, &[pr("p", 2)], &[facts("p", vec![])], 2, &hs),
        &entries,
        &[waits(WR::NotInNow)],
        &[],
        &[],
    );
}
#[test] // AC 19a
fn stale_base_blocks_only_fresh_starts_in_its_project() {
    let entries = [now("p", "001"), now("p", "002"), now("q", "001")];
    let fs = [
        facts(
            "p",
            vec![item("001", &["a"]), kept("002", &["b"], &red_ok("002"))],
        )
        .with_stale_base(),
        facts("q", vec![item("001", &["a"])]),
    ];
    check(
        &plan(&entries, &[pr("p", 2), pr("q", 2)], &fs, 4, &[]),
        &entries,
        &[waits(WR::StaleBase), R, F],
        &[resume("p", "002", a(&["b"])), fresh("q", "001", a(&["a"]))],
        &[("p", "002")],
    );
}
#[test] // AC 19b
fn stale_base_reason_precedes_area_and_limits() {
    let entries = [now("p", "001")];
    let fs = [facts(
        "p",
        vec![
            item("005", &[])
                .with_worktree()
                .with_branch()
                .with_item_lock(),
            item("001", &["a"]),
        ],
    )
    .with_stale_base()];
    check(
        &plan(&entries, &[pr("p", 1)], &fs, 1, &[]),
        &entries,
        &[waits(WR::StaleBase)],
        &[],
        &[("p", "005")],
    );
}
#[test] // AC 20a
fn resume_bypasses_limits_and_does_not_add_work_in_progress() {
    let fs = [facts(
        "p",
        vec![
            kept("002", &["b"], &red_ok("002")).with_recorded_areas(a(&["b"])),
            item("003", &["c"]),
        ],
    )];
    let entries = [now("p", "002"), now("p", "003")];
    for (project, overall, second, starts) in [
        (1, 1, pl(1, 1), vec![resume("p", "002", a(&["b"]))]),
        (2, 1, ol(1, 1), vec![resume("p", "002", a(&["b"]))]),
        (
            2,
            2,
            F,
            vec![resume("p", "002", a(&["b"])), fresh("p", "003", a(&["c"]))],
        ),
        (0, 0, pl(1, 0), vec![resume("p", "002", a(&["b"]))]),
    ] {
        check(
            &plan(&entries, &[pr("p", project)], &fs, overall, &[]),
            &entries,
            &[R, second],
            &starts,
            &[("p", "002")],
        );
    }
    let entries = [now("p", "003"), now("p", "002")];
    check(
        &plan(&entries, &[pr("p", 1)], &fs, 1, &[]),
        &entries,
        &[pl(1, 1), R],
        &[resume("p", "002", a(&["b"]))],
        &[("p", "002")],
    );
}
#[test] // AC 20b
fn resume_checks_running_holders_then_joins_declared_and_recorded_areas() {
    let base = vec![
        kept("002", &["b"], &red_ok("002")).with_recorded_areas(a(&["a"])),
        item("003", &["a"]),
        item("004", &["b"]),
    ];
    let entries = [now("p", "002"), now("p", "003"), now("p", "004")];
    check(
        &plan(&entries, &[pr("p", 4)], &[facts("p", base.clone())], 4, &[]),
        &entries,
        &[R, held("002", "a"), held("002", "b")],
        &[resume("p", "002", a(&["b"]))],
        &[("p", "002")],
    );
    let mut busy = base;
    busy.push(
        item("007", &[])
            .with_worktree()
            .with_branch()
            .with_item_lock()
            .with_recorded_areas(a(&["b"])),
    );
    check(
        &plan(&entries, &[pr("p", 4)], &[facts("p", busy)], 4, &[]),
        &entries,
        &[held("007", "b"), held("002", "a"), held("007", "b")],
        &[],
        &[("p", "002"), ("p", "007")],
    );
    let entries = [now("p", "002"), now("p", "003")];
    let fs = [facts(
        "p",
        vec![
            kept("002", &["a"], &red_ok("002")).with_recorded_areas(a(&["b"])),
            item("003", &["a", "b"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 4)], &fs, 4, &[]),
        &entries,
        &[R, held("002", "a")],
        &[resume("p", "002", a(&["a"]))],
        &[("p", "002")],
    );
    let mut rows = red_ok("001");
    rows.extend(red_ok("002"));
    let entries = [now("p", "001"), now("p", "002")];
    let fs = [facts(
        "p",
        vec![kept("001", &["a"], &rows), kept("002", &["b"], &rows)],
    )];
    check(
        &plan(&entries, &[pr("p", 4)], &fs, 4, &[]),
        &entries,
        &[R, held("001", "*")],
        &[resume("p", "001", a(&["a"]))],
        &[("p", "001"), ("p", "002")],
    );
}
#[test] // AC 21a
fn other_lists_never_start_but_their_kept_items_still_hold_areas() {
    let entries = [later("p", "008"), now("p", "001"), next("p", "003")];
    let fs = [facts(
        "p",
        vec![
            kept("008", &["a"], &red_ok("008")).with_recorded_areas(a(&["a"])),
            item("001", &["a"]),
            item("003", &["c"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 4, &[]),
        &entries,
        &[waits(WR::NotInNow), held("008", "a"), waits(WR::NotInNow)],
        &[],
        &[("p", "008")],
    );
}
fn odd_entries() -> Vec<QueueEntry> {
    vec![
        next("p", "004"),
        next("p", "003"),
        now("p", "001"),
        now("z", "001"),
        later("p", "002"),
        now("p", "004"),
        now("p", "001"),
    ]
}
fn odd_facts() -> ProjectFacts {
    facts(
        "p",
        vec![
            item("001", &["a"]),
            item("002", &["b"]),
            item("003", &["c"]),
            item("004", &["d"]),
        ],
    )
}
#[test] // AC 21b
fn now_entries_are_decided_first_output_keeps_input_order_and_duplicates_run() {
    let entries = odd_entries();
    check(
        &plan(&entries, &[pr("p", 2)], &[odd_facts()], 4, &[]),
        &entries,
        &[
            Running,
            waits(WR::NotInNow),
            F,
            waits(WR::UnknownProject),
            waits(WR::NotInNow),
            F,
            Running,
        ],
        &[fresh("p", "001", a(&["a"])), fresh("p", "004", a(&["d"]))],
        &[],
    );
}
#[test] // AC 22
fn progress_is_sorted_deduplicated_and_excludes_branches_dead_children_and_new_starts() {
    let entries = [now("p", "007")];
    let fs = [
        facts(
            "p",
            vec![
                item("003", &[]).with_worktree().with_branch(),
                item("001", &[]).with_item_lock(),
                item("004", &[]).with_branch(),
                item("002", &[]),
                item("007", &["g"]),
            ],
        ),
        facts("q", vec![item("001", &[]).with_old_layout().with_branch()]),
    ];
    let hs = [
        here(fresh("p", "005", a(&["e"])), true),
        here(fresh("p", "006", a(&["f"])), false),
    ];
    check(
        &plan(&entries, &[pr("p", 9), pr("q", 9)], &fs, 9, &hs),
        &entries,
        &[held("001", "*")],
        &[],
        &[("p", "001"), ("p", "003"), ("p", "005"), ("q", "001")],
    );
}
#[test] // AC 23
fn deterministic_plans_merge_repeated_facts_fail_closed_and_choose_smallest_limit() {
    let entries = odd_entries();
    let one = plan(&entries, &[pr("p", 2)], &[odd_facts()], 4, &[]);
    check(
        &one,
        &entries,
        &[
            Running,
            waits(WR::NotInNow),
            F,
            waits(WR::UnknownProject),
            waits(WR::NotInNow),
            F,
            Running,
        ],
        &[fresh("p", "001", a(&["a"])), fresh("p", "004", a(&["d"]))],
        &[],
    );
    assert_eq!(one, plan(&entries, &[pr("p", 2)], &[odd_facts()], 4, &[]));
    let entries = [
        now("p", "006"),
        now("p", "003"),
        now("p", "010"),
        now("p", "002"),
    ];
    let mut items = holder_items();
    let one = plan(
        &entries,
        &[pr("p", 9)],
        &[facts("p", items.clone())],
        9,
        &[],
    );
    items.reverse();
    assert_eq!(
        one,
        plan(&entries, &[pr("p", 9)], &[facts("p", items)], 9, &[])
    );
    let (entries, mut projects, mut fs) = two_projects();
    let one = plan(&entries, &projects, &fs, 2, &[]);
    projects.reverse();
    fs.reverse();
    assert_eq!(one, plan(&entries, &projects, &fs, 2, &[]));
    let entries = [now("p", "001"), now("p", "002"), now("p", "003")];
    let mut items = area_items();
    items.push(item("001", &[]));
    check(
        &plan(&entries, &[pr("p", 2)], &[facts("p", items)], 2, &[]),
        &entries,
        &[F, held("001", "*"), held("001", "*")],
        &[fresh("p", "001", w())],
        &[],
    );
    let fs = [
        facts("p", area_items()),
        facts(
            "p",
            vec![
                item("001", &[])
                    .with_worktree()
                    .with_branch()
                    .with_item_lock(),
            ],
        )
        .with_stale_base(),
    ];
    check(
        &plan(&entries, &[pr("p", 2)], &fs, 2, &[]),
        &entries,
        &[Running, waits(WR::StaleBase), waits(WR::StaleBase)],
        &[],
        &[("p", "001")],
    );
    let fs = [facts(
        "p",
        vec![
            item("001", &["a"]),
            item("002", &["b"]),
            item("003", &["c"]),
        ],
    )];
    check(
        &plan(&entries, &[pr("p", 2), pr("p", 1)], &fs, 4, &[]),
        &entries,
        &[F, pl(1, 1), pl(1, 1)],
        &[fresh("p", "001", a(&["a"]))],
        &[],
    );
    // Session and runner slots belong to the caller, never this pure planner.
    let entries = [now("p", "001"), now("p", "002")];
    for limits in [
        QueueLimits::new(2, 0, 0),
        QueueLimits::new(2, u32::MAX, u32::MAX),
    ] {
        check(
            &plan_queue(&entries, &[pr("p", 2)], &fs, &limits, &[]),
            &entries,
            &[F, F],
            &[fresh("p", "001", a(&["a"])), fresh("p", "002", a(&["b"]))],
            &[],
        );
    }
}
