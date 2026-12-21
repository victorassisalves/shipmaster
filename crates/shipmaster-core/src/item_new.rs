//! Item 105: a new item file in the house form, for `shipmaster item new`.
use crate::{Refusal, RefusalCode};

pub const ITEM_NEW_SCHEMA: &str = "shipmaster-item-new";
pub const ITEM_NEW_VERSION: u32 = 1;

/// Whether `slug` is a slug of an item file: 1 to 60 of `a` to `z` and `0` to `9`, in words
/// joined by one `-`.
pub fn is_item_slug(slug: &str) -> bool {
    (1..=60).contains(&slug.len())
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// The title from a slug: a space for each `-`, the first letter in upper case (choice 3).
pub fn item_title(slug: &str) -> String {
    let words = slug.replace('-', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The new file of item `id` with `title`: each part of the ready card left empty, and a fill
/// marker only where no part of the card is judged (choice 4).
pub fn item_template(id: &str, title: &str) -> String {
    format!(
        "# Item {id}: {title}

<fill: a Lane: line, behavior or mechanical, and an Area: line with the areas it touches>

<fill: what changes, in a few bullets; what must come before this item>

## Discovery card

- Problem:
- Success signal:
- Out of this item:
- Process:

## Choices

## Behavior

<fill: what the program does, with its exact texts and exit codes>

## Frozen interface

## Acceptance criteria (countable)

## Limits and open points for later items (not tested here)

<fill: what this item leaves out, and why>

## Pre-RED gate

- Anchor:
- Result:
- Cases:
- Product lines:
- Adversarial check:

## Expected size

<fill: the cases, and the product lines measured against main>
"
    )
}

/// `shipmaster item new` inside an agent session that shipmaster started (choice 8).
pub fn item_new_session_refusal(marker: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        "shipmaster item new does not run inside an agent session that shipmaster started",
        &format!(
            "{marker} or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never writes a card for a person"
        ),
        &format!(
            "run shipmaster item new from your own shell, outside every agent session; if this shell is not one, run unset {marker} ORQ_SESSION, then run shipmaster item new again"
        ),
    )
    .with_kind(RefusalCode::ItemInAgentSession)
}
