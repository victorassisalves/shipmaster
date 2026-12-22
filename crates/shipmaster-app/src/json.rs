//! The v1 documents shared by the entry points (item 080). Each function returns the
//! document as a `serde_json::Value` and prints nothing.
use crate::item::{ItemCheck, ItemNew};
use serde_json::{Map, Value, json};
use shipmaster_core::{
    Areas, AttemptEnd, AttemptNumbers, AttemptResult, AttemptStart, ItemHolder, ItemNumbers,
    ItemStatus, JournalRow, NOT_MEASURED, Numbers, OUTSIDE_EFFORT, OutsideWaitStart, OutsideWaits,
    PendingAnswer, PendingChoice, PendingEntry, PendingMessage, PendingView, Phase, QueueSpec,
    Refusal, RunStep, Sha, SlotKind, SlotState, StatusView, Sums, Tokens, outside_median,
};
use shipmaster_core::{CardSource, ItemSpec, Lane, MainFile, MarkBlock, ReadyCard, ReadyGap};
use std::path::Path;

/// The `shipmaster-error` document of `refusal`, refused by `command` (item 082).
pub fn refusal_document(command: &str, refusal: &Refusal) -> Value {
    let args: Map<String, Value> = refusal
        .args()
        .iter()
        .map(|(key, value)| ((*key).to_owned(), json!(value)))
        .collect();
    error_json(
        command,
        refusal.code(),
        refusal.by(),
        refusal.what(),
        (refusal.why(), refusal.next()),
        refusal.text(),
        args,
    )
}

/// The `shipmaster-error` document with code `usage` for the usage `line` of `command` (item 082).
pub fn usage_document(command: &str, line: &str) -> Value {
    let what = line.strip_prefix("shipmaster: usage: ").unwrap_or(line);
    error_json(
        command,
        shipmaster_core::refusal_code::USAGE,
        "shipmaster",
        what,
        ("", ""),
        line,
        Map::new(),
    )
}

/// The `shipmaster-answer` document: `answer`, written for `view`'s queue file, and its `text` (item 082).
pub fn answer_document(view: &PendingView, answer: &PendingAnswer, text: &str) -> Value {
    json!({
        "schema": shipmaster_core::ANSWER_SCHEMA,
        "version": shipmaster_core::ANSWER_VERSION,
        "file": view.file().display().to_string(),
        "answer": answer_json(answer),
        "text": text,
    })
}

/// Item 082: the `shipmaster-error` document, version 1.
fn error_json(
    command: &str,
    code: &str,
    by: &str,
    what: &str,
    (why, next): (&str, &str),
    text: &str,
    args: Map<String, Value>,
) -> Value {
    json!({
        "schema": shipmaster_core::ERROR_SCHEMA,
        "version": shipmaster_core::ERROR_VERSION,
        "command": command,
        "code": code,
        "by": by,
        "what": what,
        "why": why,
        "next": next,
        "text": text,
        "lines": text.split('\n').collect::<Vec<_>>(),
        "args": args,
    })
}

/// `*` when whole, else the names joined by `,` (the view's text).
fn areas_json(areas: &Areas) -> String {
    if areas.is_whole() {
        "*".into()
    } else {
        areas.names().join(",")
    }
}

fn row_json(row: &JournalRow) -> Value {
    match row {
        JournalRow::Start(start) => json!({
            "kind": "start",
            "phase": start.key().phase().name(),
            "attempt": start.key().attempt(),
            "at": start.at().to_string(),
            "result": Value::Null,
        }),
        JournalRow::End(end) => json!({
            "kind": "end",
            "phase": end.key().phase().name(),
            "attempt": end.key().attempt(),
            "at": end.at().to_string(),
            "result": end.result().name(),
        }),
        _ => Value::Null,
    }
}

fn item_status_json(folder: &Path, project: &str, key: &str, item: &ItemStatus) -> Value {
    let item_lock = item.item_lock().map(|state| {
        let path = folder
            .join("items")
            .join(format!("{project}-{}.lock", item.id()));
        let holder = state.holder();
        json!({
            "path": path.display().to_string(),
            "held": state.held(),
            "pid": holder.map(ItemHolder::pid),
            "since": holder.map(|h| h.since().to_string()),
            "areas": holder.map(|h| areas_json(h.areas())),
        })
    });
    let run_lock = item.run_lock().map(|h| {
        json!({
            "path": h.path(),
            "pid": h.pid(),
            "item": h.item(),
            "since": h.since().map(|since| since.to_string()),
        })
    });
    json!({
        "id": item.id(),
        "display_id": format!("{key}-{}", item.id()),
        "areas": areas_json(item.areas()),
        "held_areas": item.held_areas().map(areas_json),
        "item_file_error": item.item_file_error(),
        "worktree": item.worktree().map(|p| p.display().to_string()),
        "old_layout": item.old_layout(),
        "branches": item.branches(),
        "item_lock": item_lock,
        "item_lock_error": item.item_lock_error(),
        "run_lock": run_lock,
        "run_lock_error": item.run_lock_error(),
        "step": item.step().map(RunStep::name),
        "title": item.title(),
        "last_row": item.rows().last().map_or(Value::Null, row_json),
        "ready": ready_json(item.ready()),
        "source": source_json(item.source()),
        "card": {
            "complete": item.card().complete(),
            "criteria": item.card().criteria(),
            "gaps": item.card().gaps().iter().map(|gap| gap.name()).collect::<Vec<_>>(),
            "text": item.card().text(),
        },
    })
}

/// Item 103 choice 5: the ready card, the same in `shipmaster-status` and
/// `shipmaster-item-check`.
fn ready_json(card: &ReadyCard) -> Value {
    json!({
        "complete": card.complete(),
        "gaps": card.gaps().iter().map(|gap| gap.code()).collect::<Vec<_>>(),
        "owners": card.owners().iter().map(|owner| owner.code()).collect::<Vec<_>>(),
        "text": card.text(),
    })
}

fn source_json(source: Option<&CardSource>) -> Value {
    source.map_or(
        Value::Null,
        |source| json!({"url": source.url, "label": source.label}),
    )
}

/// Item 105: the `shipmaster-item-new` document.
pub fn item_new_document(new: &ItemNew) -> Value {
    json!({
        "schema": shipmaster_core::ITEM_NEW_SCHEMA,
        "version": shipmaster_core::ITEM_NEW_VERSION,
        "project": new.project().display().to_string(),
        "item": new.id(),
        "file": new.file(),
        "title": new.title(),
        "check_command": new.check_command(),
        "text": new.summary(),
    })
}

/// Item 106: the `shipmaster-item-ready` document, version 1.
pub fn item_ready_document(ready: &crate::item::ItemReady) -> Value {
    json!({
        "schema": shipmaster_core::ITEM_READY_SCHEMA,
        "version": shipmaster_core::ITEM_READY_VERSION,
        "file": ready.file().display().to_string(),
        "project": ready.project(),
        "item": ready.id(),
        "from": ready.from(),
        "changed": ready.changed(),
        "position": ready.position(),
        "queue_runs": ready.queue_runs(),
        "next_command": ready.next_command(),
        "text": ready.summary(),
    })
}

/// Item 103: the `shipmaster-item-check` document, version 1.
pub fn item_check_document(check: &ItemCheck) -> Value {
    let spec = check.spec();
    let facts = spec.map(|spec| spec.ready_facts());
    let gate = facts.map(|facts| &facts.gate);
    let limits = check.limits();
    let card = check.card();
    let mark = check.mark();
    let requirements: Vec<Value> = ReadyGap::ALL
        .iter()
        .map(|&gap| {
            json!({
                "applies": shipmaster_core::applies(gap, spec),
                "code": gap.code(),
                "field": gap.field(),
                "gap": card.gap_text(gap),
                "met": card.met(gap, spec),
                "owner": gap.owner().code(),
            })
        })
        .collect();
    let lane = spec
        .filter(|spec| spec.ready_facts().lane_line)
        .map(|spec| match spec.lane() {
            Lane::Behavior => "behavior",
            Lane::Mechanical => "mechanical",
        });
    json!({
        "schema": shipmaster_core::ITEM_CHECK_SCHEMA,
        "version": shipmaster_core::ITEM_CHECK_VERSION,
        "project": check.project().display().to_string(),
        "item": check.id(),
        "file": check.file(),
        "item_file_error": check.item_file_error(),
        "title": spec.map(ItemSpec::title),
        "lane": lane,
        "source": source_json(facts.and_then(|facts| facts.source.as_ref())),
        "ready": ready_json(card),
        "record": {
            "anchor": gate.and_then(|g| g.anchor.as_deref()),
            "anchor_on_main": mark.anchor_on_main(),
            "anchor_behind": mark.anchor_behind(),
            "result": gate.and_then(|g| g.result.as_deref()),
            "cases": gate.and_then(|g| g.cases),
            "product_lines": gate.and_then(|g| g.product_lines),
            "adversarial": gate.and_then(|g| g.adversarial.as_deref()),
            "weighted_hundredths": gate
                .and_then(|g| g.product_lines)
                .map(|n| limits.weighted_hundredths(n)),
            "case_limit": limits.cases,
            "line_limit": limits.lines,
            "overrun_percent": limits.overrun_percent,
        },
        "requirements": requirements,
        "text": check.summary(),
        "state": mark.state(),
        "can_mark_ready": mark.can_mark_ready(),
        "blocked_by": mark.blocks().iter().map(block_json).collect::<Vec<_>>(),
        "notes": mark.notes().iter().map(block_json).collect::<Vec<_>>(),
        "main": {
            "base": mark.base(),
            "file": mark.file().map(MainFile::name),
            "error": mark.error(),
        },
    })
}

fn block_json(block: &MarkBlock) -> Value {
    json!({"code": block.code(), "text": block.text()})
}

fn slot_json(index: usize, slot: &SlotState) -> Value {
    json!({
        "index": index + 1,
        "state": slot.name(),
        "pid": slot.pid(),
        "alive": slot.alive(),
        "session_dir": slot.session_dir(),
        "detail": slot.detail(),
        "path": slot.path().map(|p| p.display().to_string()),
    })
}

/// Item 149: an entry's `message`, its note masked.
fn message_json(message: &PendingMessage) -> Value {
    let answer = message.answer();
    let attempt = message.attempt();
    json!({
        "at": answer.at().to_string(),
        "attempt": attempt.map(|(_, number)| number),
        "choice": answer.choice().name(),
        "id": answer.id(),
        "note": answer
            .note()
            .map(|note| shipmaster_adapter_agent::events::mask(note.text(), &[])),
        "phase": attempt.map(|(phase, _)| phase.name()),
        "result": message.result().map(AttemptResult::name),
        "state": message.state().name(),
        "to": "agent",
    })
}

/// The `shipmaster-status` document (item 028).
pub fn status_document(spec: &QueueSpec, view: &StatusView) -> Value {
    let folder = spec.folder();
    let limits = view.limits();
    let projects: Vec<Value> = view
        .projects()
        .iter()
        .map(|project| {
            let name = project.name();
            let in_progress: Vec<&str> = view
                .in_progress()
                .iter()
                .filter(|(p, _)| p == name)
                .map(|(_, id)| id.as_str())
                .collect();
            json!({
                "name": name,
                "key": project.key(),
                "path": project.path().display().to_string(),
                "problem": project.problem(),
                "card_gate": project.card_gate(),
                "stale_base": match (project.base_state(), project.base_error()) {
                    (Some(state), _) => state.name(),
                    (None, Some(_)) => "unknown",
                    (None, None) => "not_checked",
                },
                "stale_base_behind": match project.base_state() {
                    Some(shipmaster_core::BaseState::Current) => Some(0),
                    Some(shipmaster_core::BaseState::Behind(n)) => Some(n),
                    _ => None,
                },
                "stale_base_detail": match (project.base_state(), project.base_error()) {
                    (Some(state), _) => state.detail().map(str::to_owned),
                    (None, error) => error.map(str::to_owned),
                },
                "wip": {"used": view.project_wip_used(name), "allowed": project.wip()},
                "in_progress": in_progress,
                "items": project
                    .items()
                    .iter()
                    .map(|item| item_status_json(&folder, name, project.key(), item))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let slots = |kind: SlotKind| -> Vec<Value> {
        view.slots(kind)
            .iter()
            .enumerate()
            .map(|(index, slot)| slot_json(index, slot))
            .collect()
    };
    let entries: Vec<Value> = view
        .entries()
        .iter()
        .map(|entry| {
            json!({
                "list": entry.list(),
                "listed": entry.listed(),
                "project": entry.entry().project(),
                "item": entry.entry().item(),
                "state": entry.word(),
                "start": entry.start(),
                "reason": entry.reason(),
                "phase": entry.phase().map(Phase::name),
                "holder": entry.holder(),
                "area": entry.area(),
                "text": entry.text(),
                "answer": entry.answer().map(PendingChoice::name),
                "closure": entry.closure().map(closure_json),
                "message": entry.message().map(message_json),
            })
        })
        .collect();
    json!({
        "schema": shipmaster_core::STATUS_SCHEMA,
        "version": shipmaster_core::STATUS_VERSION,
        "file": view.file().display().to_string(),
        "limits": {
            "wip": {"used": view.wip_used(), "allowed": limits.wip()},
            "sessions": {"used": view.slots_used(SlotKind::Session), "allowed": limits.sessions()},
            "runners": {"used": view.slots_used(SlotKind::Runner), "allowed": limits.runners()},
        },
        "projects": projects,
        "slots": {"sessions": slots(SlotKind::Session), "runners": slots(SlotKind::Runner)},
        "entries": entries,
        "item_locks_error": view.item_locks_error(),
    })
}

/// Item 133: a status entry's closing.
fn closure_json(closed: &shipmaster_core::ClosedRow) -> Value {
    json!({
        "at": closed.at().to_string(),
        "by": closed.by(),
        "evidence": {"source": closed.source().name(), "ref": closed.reference()},
    })
}

fn path_json(path: Option<&Path>) -> Value {
    path.map_or(Value::Null, |path| json!(path.display().to_string()))
}

fn entry_json(entry: &PendingEntry) -> Value {
    json!({
        "id": entry.id(),
        "project": entry.project(),
        "item": entry.item(),
        "list": entry.list(),
        "reason": entry.reason(),
        "phase": entry.phase().map(Phase::name),
        "attempt": entry.attempt(),
        "why": entry.why(),
        "action": entry.action(),
        "next": entry.next(),
        "command": entry.command().map_or(Value::Null, |command| json!({
            "argv": command.argv(),
            "text": command.text(),
        })),
        "wrong_test": entry.wrong_test(),
        "branches": entry.branches(),
        "evidence": {
            "item_file": path_json(entry.item_file()),
            "journal": path_json(entry.journal()),
            "log": path_json(entry.log()),
            "worktree": path_json(entry.worktree()),
            "wrong_test_report": path_json(entry.wrong_test_report()),
        },
        "pr": entry.pr().map_or(Value::Null, |(number, url)| json!({
            "number": number,
            "url": url,
        })),
        "refusal": entry.refusal(),
        "merged": entry.merged().map_or(Value::Null, |merged| json!({
            "lock": merged.lock(),
            "pr": merged.pr(),
        })),
        "decisions": entry.decisions().iter().map(|decision| json!({
            "label": decision.label(),
            "text": decision.text(),
        })).collect::<Vec<_>>(),
        "answer": entry.answer().map_or(Value::Null, answer_json),
        "held": entry.held(),
        "answers": entry
            .answer_choices()
            .into_iter()
            .map(PendingChoice::name)
            .collect::<Vec<_>>(),
        // Item 145: the messages the entry takes; `to` has one value, `agent`.
        "accepts": entry.accepts().iter().map(|accept| json!({
            "choice": accept.choice().name(),
            "note": accept.note().name(),
            "to": "agent",
        })).collect::<Vec<_>>(),
    })
}

/// The `answer` object of an entry, and of the `shipmaster-answer` document (item 082).
fn answer_json(answer: &PendingAnswer) -> Value {
    json!({
        "id": answer.id(),
        "choice": answer.choice().name(),
        "at_row": answer.at_row().map(|at| at.to_string()),
        "at": answer.at().to_string(),
    })
}

/// The `shipmaster-pending` document (item 053).
pub fn pending_document(view: &PendingView) -> Value {
    json!({
        "schema": shipmaster_core::PENDING_SCHEMA,
        "version": shipmaster_core::PENDING_VERSION,
        "file": view.file().display().to_string(),
        "count": view.entries().len(),
        "held": view.entries().iter().filter(|entry| entry.held()).count(),
        "entries": view.entries().iter().map(entry_json).collect::<Vec<_>>(),
    })
}

fn sha_json(sha: Option<Sha>) -> Value {
    sha.map_or(Value::Null, |sha| json!(sha.as_str()))
}

fn tokens_json(tokens: &Tokens) -> Map<String, Value> {
    let mut object = Map::new();
    object.insert("input".into(), json!(tokens.input()));
    object.insert("cache_read".into(), json!(tokens.cache_read()));
    object.insert("cache_write".into(), json!(tokens.cache_write()));
    object.insert("output".into(), json!(tokens.output()));
    object.insert("reasoning".into(), json!(tokens.reasoning()));
    object
}

fn sums_json(sums: &Sums) -> Map<String, Value> {
    let results: Map<String, Value> = [
        AttemptResult::Ok,
        AttemptResult::WrongTest,
        AttemptResult::Refused,
        AttemptResult::Failed,
        AttemptResult::Interrupted,
    ]
    .into_iter()
    .map(|r| (r.name().to_owned(), json!(sums.count(r))))
    .collect();
    let tokens: Vec<Value> = sums
        .tokens()
        .iter()
        .map(|(agent, tokens)| {
            let mut object = tokens_json(tokens);
            object.insert("agent".into(), json!(agent));
            Value::Object(object)
        })
        .collect();
    let json = json!({
        "attempts": sums.attempts(),
        "open": sums.open(),
        "closed": sums.closed(),
        "results": results,
        "timed": sums.timed(),
        "wall_ms": sums.wall_ms(),
        "cost_known": sums.cost_known(),
        "cost_usd": sums.cost_usd(),
        "tokens": tokens,
    });
    match json {
        Value::Object(object) => object,
        _ => Map::new(),
    }
}

fn attempt_json(attempt: &AttemptNumbers) -> Value {
    let key = attempt.key();
    let start = attempt.start();
    let end = attempt.end();
    let role = start.map(AttemptStart::role);
    let mut locks: Vec<&str> = vec![];
    for lock in [
        start.and_then(AttemptStart::lock),
        end.and_then(AttemptEnd::lock),
    ]
    .into_iter()
    .flatten()
    {
        if !locks.contains(&lock) {
            locks.push(lock);
        }
    }
    let guides = start.and_then(AttemptStart::guides).map(|guides| {
        guides
            .iter()
            .map(|(path, version)| (path.clone(), json!(version)))
            .collect::<Map<String, Value>>()
    });
    let fix = start.and_then(AttemptStart::fix);
    json!({
        "phase": key.phase().name(),
        "attempt": key.attempt(),
        "agent": role.map(|r| r.agent.as_str()),
        "model": role.and_then(|r| r.model.as_deref()),
        "effort": role.and_then(|r| r.effort.as_deref()),
        "pack": start.map(AttemptStart::pack),
        "guides": guides,
        "reason": fix.map(|(reason, _)| reason.name()),
        "head": sha_json(fix.map(|(_, head)| head)),
        "locks": locks,
        "started": start.map(|s| s.at().to_string()),
        "ended": end.map(|e| e.at().to_string()),
        "result": end.map(|e| e.result().name()),
        "wall_ms": attempt.wall_ms(),
        "tokens": attempt.tokens().map(|t| Value::Object(tokens_json(&t))),
        "cost_usd": end.and_then(AttemptEnd::cost_usd),
        "fix_commit": sha_json(end.and_then(AttemptEnd::fix_commit)),
    })
}

fn item_json(item: &ItemNumbers) -> Value {
    let phases: Vec<Value> = item
        .phases()
        .iter()
        .map(|(phase, sums)| {
            let mut object = sums_json(sums);
            object.insert("phase".into(), json!(phase.name()));
            Value::Object(object)
        })
        .collect();
    let rounds: Vec<Value> = item
        .rounds()
        .iter()
        .map(|round| {
            json!({
                "reason": round.reason().name(),
                "head": round.head().as_str(),
                "attempts": round.attempts(),
                "last": round.last().map(AttemptResult::name),
                "fix_commit": sha_json(round.fix_commit()),
            })
        })
        .collect();
    json!({
        "item": item.item(),
        "delivered": item.delivered(),
        "human_minutes": Value::Null,
        "attempts": item.attempts().iter().map(attempt_json).collect::<Vec<_>>(),
        "phases": phases,
        "rounds": rounds,
        "ci_fix_rounds": item.ci_fix_rounds(),
        "review_fix_rounds": item.review_fix_rounds(),
        "locks": item.locks(),
        "total": Value::Object(sums_json(item.total())),
    })
}

/// One lock of `"shipcraft"`'s items (item 041); every key from `"change_kind"` on is null
/// without a row.
fn lock_join_json(lock: &shipmaster_core::LockJoin) -> Value {
    let row = lock.row();
    json!({
        "lock": lock.lock(),
        "recorded": lock.recorded(),
        "not_measured": lock.not_measured(),
        "change_kind": row.map(|r| r.change_kind()),
        "fixes_release": row.and_then(|r| r.fixes_release()),
        "state": row.map(|r| r.state()),
        "redos": row.map(|r| r.redos()),
        "reviews": row.map(|r| {
            let (passed, refused, error) = r.reviews();
            json!({"passed": passed, "refused": refused, "error": error})
        }),
        "first_review_approved": row.and_then(|r| r.first_review_approved()),
        "red_to_merge": row.and_then(|r| r.red_to_merge()),
        "unobserved": row.map(|r| r.unobserved()),
    })
}

fn pr_delivery_json(pr: &shipmaster_core::PrDelivery) -> Value {
    json!({
        "pr": pr.pr(),
        "locks": pr.locks(),
        "rounds": pr.rounds(),
        "changes_requested": pr.changes_requested(),
        "first_round_approved": pr.first_round_approved(),
        "red_to_merge": pr.red_to_merge(),
    })
}

/// The top-level `"shipcraft"` key (item 041).
fn delivery_json(delivery: Option<&shipmaster_core::DeliveryNumbers>) -> Value {
    let Some(delivery) = delivery else {
        return Value::Null;
    };
    json!({
        "used": delivery.used(),
        "measured": delivery.measured(),
        "reason": delivery.reason(),
        "skipped_lines": delivery.skipped(),
        "items": delivery.items().iter().map(|item| json!({
            "item": item.item(),
            "not_measured": item.not_measured(),
            "locks": item.locks().iter().map(lock_join_json).collect::<Vec<_>>(),
            "prs": item.prs().iter().map(pr_delivery_json).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// The `shipmaster-report` document (items 019, 041 and 054): `orq report --json`'s, version 1 (item 019, "The JSON document"; item 041
/// adds `"shipcraft"`).
pub fn report_document(numbers: &Numbers) -> Value {
    let mut doc = json!({
        "schema": "shipmaster-report",
        "version": 1,
        "journal": numbers.path(),
        "skipped_lines": numbers.skipped(),
        "items": numbers.items().iter().map(item_json).collect::<Vec<_>>(),
        "not_measured": NOT_MEASURED,
        "shipcraft": delivery_json(numbers.delivery()),
    });
    if let (Some(waits), Value::Object(map)) = (outside_waits_json(numbers), &mut doc) {
        map.insert("outside_waits".into(), waits);
    }
    doc
}

/// Item 054: the `outside_waits` key, `None` when no item has an entry.
fn outside_waits_json(numbers: &Numbers) -> Option<Value> {
    let all = numbers.outside_waits();
    let entries: Vec<&OutsideWaits> = all.iter().flatten().collect();
    if entries.is_empty() {
        return None;
    }
    let median = outside_median(&all);
    let items: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let waits: Vec<Value> = entry
                .waits()
                .iter()
                .map(|wait| {
                    let (phase, attempt, result, lock) = match wait.start() {
                        OutsideWaitStart::Stop {
                            phase,
                            attempt,
                            result,
                        } => (
                            Some(phase.name()),
                            Some(*attempt),
                            Some(result.name()),
                            None,
                        ),
                        OutsideWaitStart::Merge { lock } => (None, None, None, Some(lock.as_str())),
                        _ => (None, None, None, None),
                    };
                    json!({
                        "kind": wait.start().kind(),
                        "phase": phase,
                        "attempt": attempt,
                        "result": result,
                        "lock": lock,
                        "from": wait.from().to_string(),
                        "until": wait.until().map(|t| t.to_string()),
                        "ended_by": wait.end().name(),
                        "ms": wait.ms(),
                    })
                })
                .collect();
            json!({
                "item": entry.item(),
                "waits": waits,
                "waited_ms": entry.waited_ms(),
                "open": entry.open(),
                "merge_waits_unknown": entry.merge_waits_unknown(),
                "outside_actions": {
                    "merges": entry.merges(),
                    "reruns": entry.reruns(),
                    "hand_repairs": entry.hand_repairs(),
                },
                "orq_actions": {
                    "sessions": entry.sessions(),
                    "repairs": entry.repairs(),
                },
            })
        })
        .collect();
    Some(json!({
        "median_ms": median.median_ms(),
        "median_items": median.items(),
        "left_out_open": median.open_items(),
        "left_out_merge_wait_unknown": median.unknown_items(),
        "effort_not_measured": OUTSIDE_EFFORT,
        "items": items,
    }))
}

/// Item 117: the `shipmaster-watch` v1 document of `page`.
pub fn watch_document(page: &crate::watch::WatchPage) -> Value {
    json!({
        "schema": shipmaster_core::WATCH_SCHEMA,
        "version": shipmaster_core::WATCH_VERSION,
        "events": page.events,
        "next": page.next,
        "more": page.more,
        "live": page.live,
        "dropped_before": page.dropped_before,
        "sessions": page.sessions,
    })
}
