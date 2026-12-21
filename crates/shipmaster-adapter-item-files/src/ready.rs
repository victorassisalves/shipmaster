//! Item 102: the parts of the ready card that the card's reader does not find: the choices,
//! the fill markers and the record of the pre-RED gate.
use crate::{Fences, criterion_number, has_text, is_heading, number_of};
use shipmaster_core::GateRecord;

const CHOICES: &str = "## Choices";
const GATE: &str = "## Pre-RED gate";

/// One line of the gate record: not seen, seen once (with its value when it has the form),
/// or seen more than once (choice 6).
#[derive(Clone, Default)]
enum Seen<T> {
    #[default]
    No,
    Once(Option<T>),
    Twice,
}
impl<T> Seen<T> {
    fn see(&mut self, value: Option<T>) {
        *self = match self {
            Seen::No => Seen::Once(value),
            _ => Seen::Twice,
        };
    }
    fn value(self) -> Option<T> {
        match self {
            Seen::Once(value) => value,
            _ => None,
        }
    }
}

/// A commit: 7 to 64 hex digits, kept as written.
fn commit(value: &str) -> Option<String> {
    ((7..=64).contains(&value.len()) && value.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| value.to_owned())
}

/// A number: ASCII digits only, that fit in 32 bits.
fn number(value: &str) -> Option<u32> {
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// `- choice <n>: <text>` at column 0, `<n>` in the form of a criterion's number.
fn is_choice(line: &str) -> bool {
    line.strip_prefix("- choice ")
        .and_then(number_of)
        .and_then(|(_, rest)| rest.strip_prefix(':'))
        .is_some_and(has_text)
}

/// The markers of one line outside a fence: `<fill:` to the next `>` on the line, one right
/// after a backtick not counted (choice 7).
fn markers(line: &str) -> u32 {
    const OPEN: &str = "<fill:";
    let mut count = 0u32;
    let mut at = 0;
    while let Some(found) = line[at..].find(OPEN) {
        let start = at + found;
        let Some(end) = line[start + OPEN.len()..].find('>') else {
            break;
        };
        if !line[..start].ends_with('`') {
            count = count.saturating_add(1);
        }
        at = start + OPEN.len() + end + 1;
    }
    count
}

/// The gate's lines, each with the reader of its value.
#[derive(Default)]
struct Record {
    anchor: Seen<String>,
    result: Seen<String>,
    cases: Seen<u32>,
    product_lines: Seen<u32>,
    adversarial: Seen<String>,
}
impl Record {
    /// Reads one line of a gate section: the whole rest of the line is the value, trimmed.
    fn line(&mut self, line: &str) {
        let value = |label: &str| line.strip_prefix(label).map(str::trim);
        if let Some(v) = value("- Anchor:") {
            self.anchor.see(commit(v));
        } else if let Some(v) = value("- Result:") {
            self.result.see((!v.is_empty()).then(|| v.to_lowercase()));
        } else if let Some(v) = value("- Cases:") {
            self.cases.see(number(v));
        } else if let Some(v) = value("- Product lines:") {
            self.product_lines.see(number(v));
        } else if let Some(v) = value("- Adversarial check:") {
            self.adversarial.see(commit(v));
        }
    }
    fn into_gate(self) -> GateRecord {
        GateRecord {
            anchor: self.anchor.value(),
            result: self.result.value(),
            cases: self.cases.value(),
            product_lines: self.product_lines.value(),
            adversarial: self.adversarial.value(),
        }
    }
}

/// Whether the file has choices, its count of fill markers, whether it has a gate section,
/// and the gate's record.
pub(crate) fn facts(text: &str) -> (bool, u32, bool, GateRecord) {
    // Inside the first `## Choices` section: `Some(true)`; after it: `Some(false)`.
    let mut choices_section: Option<bool> = None;
    let mut choices = false;
    let mut markers_left = 0u32;
    let mut in_gate = false;
    let mut gate_section = false;
    let mut record = Record::default();
    let mut fences = Fences::default();
    for line in text.lines() {
        if fences.fenced(line) {
            continue;
        }
        markers_left = markers_left.saturating_add(markers(line));
        if line.starts_with("## ") {
            choices_section = match choices_section {
                Some(true) => Some(false),
                None if is_heading(line, CHOICES) => Some(true),
                other => other,
            };
            in_gate = is_heading(line, GATE);
            gate_section |= in_gate;
            continue;
        }
        if is_choice(line) || (choices_section == Some(true) && criterion_number(line).is_some()) {
            choices = true;
        }
        if in_gate {
            record.line(line);
        }
    }
    (choices, markers_left, gate_section, record.into_gate())
}
