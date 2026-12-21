//! Item 102: the ready card (ADR-013). The item-files adapter counts the parts of an item
//! file (`ReadyFacts`); `ReadyCard::judge` says which are missing, in the order of the table.
use crate::{DiscoveryGap, ItemSpec, Lane};

/// Who fills a missing part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum GapOwner {
    Owner,
    Pm,
    Prep,
}

impl GapOwner {
    /// "owner", "pm" or "prep".
    pub fn code(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Pm => "pm",
            Self::Prep => "prep",
        }
    }
}

/// One missing part of an item file's ready card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReadyGap {
    Unread,
    TitleMissing,
    TitleTooLong,
    TitleIsId,
    Lane,
    Area,
    Section,
    Problem,
    Signal,
    Process,
    Criteria,
    CriteriaNumbering,
    Choices,
    FrozenInterface,
    Placeholders,
    Gate,
    GateAnchor,
    GateResult,
    GateLines,
    LinesOver,
    GateCases,
    CasesOver,
    Adversarial,
}
impl ReadyGap {
    /// The field of a later `shipmaster item set` that fills the part.
    pub fn field(self) -> Option<&'static str> {
        match self {
            Self::TitleMissing | Self::TitleTooLong | Self::TitleIsId => Some("title"),
            Self::Section | Self::Problem => Some("problem"),
            Self::Signal => Some("success_signal"),
            Self::Criteria | Self::CriteriaNumbering => Some("criteria"),
            _ => None,
        }
    }

    /// Every gap, in the order of the table.
    pub const ALL: &'static [ReadyGap] = &[
        Self::Unread,
        Self::TitleMissing,
        Self::TitleTooLong,
        Self::TitleIsId,
        Self::Lane,
        Self::Area,
        Self::Section,
        Self::Problem,
        Self::Signal,
        Self::Process,
        Self::Criteria,
        Self::CriteriaNumbering,
        Self::Choices,
        Self::FrozenInterface,
        Self::Placeholders,
        Self::Gate,
        Self::GateAnchor,
        Self::GateResult,
        Self::GateLines,
        Self::LinesOver,
        Self::GateCases,
        Self::CasesOver,
        Self::Adversarial,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::TitleMissing => "title_missing",
            Self::TitleTooLong => "title_too_long",
            Self::TitleIsId => "title_is_id",
            Self::Lane => "lane",
            Self::Area => "area",
            Self::Section => "section",
            Self::Problem => "problem",
            Self::Signal => "signal",
            Self::Process => "process",
            Self::Criteria => "criteria",
            Self::CriteriaNumbering => "criteria_numbering",
            Self::Choices => "choices",
            Self::FrozenInterface => "frozen_interface",
            Self::Placeholders => "placeholders",
            Self::Gate => "gate",
            Self::GateAnchor => "gate_anchor",
            Self::GateResult => "gate_result",
            Self::GateLines => "gate_lines",
            Self::LinesOver => "lines_over",
            Self::GateCases => "gate_cases",
            Self::CasesOver => "cases_over",
            Self::Adversarial => "adversarial",
        }
    }
    pub fn owner(self) -> GapOwner {
        match self {
            Self::TitleMissing
            | Self::TitleTooLong
            | Self::TitleIsId
            | Self::Section
            | Self::Problem
            | Self::Signal => GapOwner::Owner,
            Self::Criteria | Self::CriteriaNumbering => GapOwner::Pm,
            _ => GapOwner::Prep,
        }
    }
    /// A mechanical item never has this gap.
    pub fn behavior_only(self) -> bool {
        matches!(
            self,
            Self::Choices
                | Self::FrozenInterface
                | Self::GateCases
                | Self::CasesOver
                | Self::Adversarial
        )
    }
    /// The gap of item 052 with the same code, if any.
    fn discovery(self) -> Option<DiscoveryGap> {
        match self {
            Self::Unread => Some(DiscoveryGap::Unread),
            Self::Section => Some(DiscoveryGap::Section),
            Self::Problem => Some(DiscoveryGap::Problem),
            Self::Signal => Some(DiscoveryGap::Signal),
            Self::Criteria => Some(DiscoveryGap::Criteria),
            _ => None,
        }
    }
}

/// The discovery card's `- Source:` bullet: a url and an optional label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSource {
    pub url: String,
    pub label: Option<String>,
}

/// The lines of `## Pre-RED gate`, each `None` when missing, in another form or written twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateRecord {
    pub anchor: Option<String>,
    /// In lowercase.
    pub result: Option<String>,
    pub cases: Option<u32>,
    pub product_lines: Option<u32>,
    pub adversarial: Option<String>,
}

/// What the item-files adapter counts in an item file beside `ItemSpec`'s other parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadyFacts {
    pub title_prefix: bool,
    pub lane_line: bool,
    pub area_names: bool,
    pub process: bool,
    pub criteria_numbers: Vec<String>,
    pub choices: bool,
    pub fill_markers: u32,
    pub gate_section: bool,
    pub gate: GateRecord,
    pub source: Option<CardSource>,
}

/// The limits the judge receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyLimits {
    pub title: u32,
    pub cases: u32,
    pub lines: u32,
    pub overrun_percent: u32,
}
impl Default for ReadyLimits {
    /// 60 characters, 24 cases, 1,000 product lines, factor 1.36.
    fn default() -> Self {
        Self {
            title: 60,
            cases: 24,
            lines: 1000,
            overrun_percent: 136,
        }
    }
}
impl ReadyLimits {
    /// The expected lines, in hundredths.
    pub fn weighted_hundredths(&self, measured: u32) -> u64 {
        u64::from(measured) * u64::from(self.overrun_percent)
    }
}

/// The ready card's gaps, in the order of the table, each with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyCard {
    gaps: Vec<ReadyGap>,
    texts: Vec<String>,
}
impl ReadyCard {
    /// The gaps of `spec`. An unread discovery card gives `unread()` (choice 3).
    pub fn judge(spec: &ItemSpec, limits: ReadyLimits) -> ReadyCard {
        if spec.card().gaps().contains(&DiscoveryGap::Unread) {
            return Self::unread();
        }
        let facts = spec.ready_facts();
        let behavior = spec.lane() == Lane::Behavior;
        let mut card = ReadyCard {
            gaps: Vec::new(),
            texts: Vec::new(),
        };
        for &gap in ReadyGap::ALL {
            if gap.behavior_only() && !behavior {
                continue;
            }
            if let Some(text) = gap_text(gap, spec, facts, limits) {
                card.gaps.push(gap);
                card.texts.push(text);
            }
        }
        card
    }
    /// The one gap `unread`.
    pub fn unread() -> ReadyCard {
        ReadyCard {
            gaps: vec![ReadyGap::Unread],
            texts: vec![DiscoveryGap::Unread.text().to_owned()],
        }
    }
    pub fn gaps(&self) -> &[ReadyGap] {
        &self.gaps
    }
    /// The owners of the gaps, each once, sorted by code.
    pub fn owners(&self) -> Vec<GapOwner> {
        let mut owners: Vec<GapOwner> = self.gaps.iter().map(|gap| gap.owner()).collect();
        owners.sort_by_key(|owner| owner.code());
        owners.dedup();
        owners
    }
    /// Choice 3: whether `spec` has `gap`: `Some(false)` when the card has it, `None` when it
    /// does not apply or was not judged, else `Some(true)`. `spec` is `None` for an unread file.
    pub fn met(&self, gap: ReadyGap, spec: Option<&ItemSpec>) -> Option<bool> {
        if self.gaps.contains(&gap) {
            return Some(false);
        }
        let spec = spec?;
        let facts = spec.ready_facts();
        let unjudged = match gap {
            ReadyGap::TitleTooLong | ReadyGap::TitleIsId => !facts.title_prefix,
            ReadyGap::Problem | ReadyGap::Signal => {
                spec.card().gaps().contains(&DiscoveryGap::Section)
            }
            ReadyGap::LinesOver => facts.gate.product_lines.is_none(),
            ReadyGap::CasesOver => facts.gate.cases.is_none(),
            _ => false,
        };
        (applies(gap, Some(spec)) && !unjudged).then_some(true)
    }
    /// No gap.
    pub fn complete(&self) -> bool {
        self.gaps.is_empty()
    }
    /// The text of one gap the card has.
    pub fn gap_text(&self, gap: ReadyGap) -> Option<&str> {
        let index = self.gaps.iter().position(|g| *g == gap)?;
        self.texts.get(index).map(String::as_str)
    }
    /// The gaps' texts joined with `, `; empty when complete.
    pub fn text(&self) -> String {
        self.texts.join(", ")
    }
}

/// Whether `gap` applies to `spec`: not a part of the behavior lane on a mechanical item.
/// Every part applies to an unread file (`None`).
pub fn applies(gap: ReadyGap, spec: Option<&ItemSpec>) -> bool {
    !(gap.behavior_only() && spec.is_some_and(|spec| spec.lane() != Lane::Behavior))
}

/// Hundredths as `<whole>.<two digits>`.
fn hundredths(value: u64) -> String {
    format!("{}.{:02}", value / 100, value % 100)
}

/// The gap's text when `spec` has it; `None` when the part is there. `Unread` is never
/// judged here.
fn gap_text(
    gap: ReadyGap,
    spec: &ItemSpec,
    facts: &ReadyFacts,
    limits: ReadyLimits,
) -> Option<String> {
    let fixed = |missing: bool, text: &str| missing.then(|| text.to_owned());
    let gate = &facts.gate;
    let title = spec.title().trim();
    match gap {
        ReadyGap::Unread => None,
        ReadyGap::TitleMissing => fixed(!facts.title_prefix, "no # Item <id>: <title> first line"),
        ReadyGap::TitleTooLong => {
            let n = title.chars().count();
            (facts.title_prefix && n > limits.title as usize)
                .then(|| format!("the title has {n} characters, over {}", limits.title))
        }
        ReadyGap::TitleIsId => fixed(
            facts.title_prefix && title_is_id(title, spec.id()),
            "the title only repeats the item's id",
        ),
        ReadyGap::Lane => fixed(
            !facts.lane_line,
            "no Lane: behavior or Lane: mechanical line",
        ),
        ReadyGap::Area => fixed(!facts.area_names, "no Area: line with a name"),
        ReadyGap::Section | ReadyGap::Problem | ReadyGap::Signal | ReadyGap::Criteria => {
            let found = gap.discovery()?;
            spec.card()
                .gaps()
                .contains(&found)
                .then(|| found.text().to_owned())
        }
        ReadyGap::Process => fixed(
            !facts.process,
            "no Process bullet with text under ## Discovery card",
        ),
        ReadyGap::CriteriaNumbering => {
            // Choice 13: count each number in one pass, name them in a second one.
            let numbers = &facts.criteria_numbers;
            let mut seen: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
            for n in numbers {
                *seen.entry(n.as_str()).or_default() += 1;
            }
            // Named once, in the order of their first line.
            let mut twice: Vec<&str> = Vec::new();
            for n in numbers {
                if let Some(count) = seen.get_mut(n.as_str())
                    && *count > 1
                {
                    *count = 0;
                    twice.push(n);
                }
            }
            (!twice.is_empty()).then(|| {
                format!(
                    "criterion numbers appear twice under ## Acceptance criteria: {}",
                    twice.join(", ")
                )
            })
        }
        ReadyGap::Choices => fixed(
            !facts.choices,
            "no numbered line under ## Choices and no - choice <n>: bullet",
        ),
        ReadyGap::FrozenInterface => fixed(
            spec.interface().is_none_or(|text| text.trim().is_empty()),
            "no ## Frozen interface section with text",
        ),
        ReadyGap::Placeholders => (facts.fill_markers > 0).then(|| {
            format!(
                "{} <fill:...> markers left\n<fill: what goes here>",
                facts.fill_markers
            )
        }),
        ReadyGap::Gate => fixed(!facts.gate_section, "no ## Pre-RED gate section"),
        ReadyGap::GateAnchor => fixed(
            gate.anchor.is_none(),
            "no single - Anchor: <commit> line under ## Pre-RED gate",
        ),
        ReadyGap::GateResult => fixed(
            gate.result.as_deref() != Some("passed"),
            "no single - Result: passed line under ## Pre-RED gate",
        ),
        ReadyGap::GateLines => fixed(
            gate.product_lines.is_none(),
            "no single - Product lines: <n> line under ## Pre-RED gate",
        ),
        ReadyGap::LinesOver => {
            let n = gate.product_lines?;
            let weighted = limits.weighted_hundredths(n);
            (weighted > u64::from(limits.lines) * 100).then(|| {
                format!(
                    "{n} product lines x {} = {}, over {}; split the item",
                    hundredths(u64::from(limits.overrun_percent)),
                    hundredths(weighted),
                    limits.lines
                )
            })
        }
        ReadyGap::GateCases => fixed(
            gate.cases.is_none(),
            "no single - Cases: <n> line under ## Pre-RED gate",
        ),
        ReadyGap::CasesOver => {
            let n = gate.cases?;
            (n > limits.cases).then(|| format!("{n} cases, over {}; split the item", limits.cases))
        }
        ReadyGap::Adversarial => fixed(
            gate.adversarial.is_none(),
            "no single - Adversarial check: <commit> line under ## Pre-RED gate",
        ),
    }
}

/// The words of `text` in lowercase: runs of letters, digits and `_`.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Choice 5: the title is the id, `item` and the id, or one word with no space that ends in
/// the id. Letter case and punctuation do not count.
fn title_is_id(title: &str, id: &str) -> bool {
    let id = words(id);
    if id.is_empty() {
        return false;
    }
    let title_words = words(title);
    title_words == id
        || title_words
            .split_first()
            .is_some_and(|(first, rest)| first == "item" && rest == id)
        || (!title.chars().any(char::is_whitespace) && title_words.ends_with(&id))
}

impl ItemSpec {
    /// Replaces the facts the ready card is judged on.
    pub fn with_ready_facts(mut self, facts: ReadyFacts) -> ItemSpec {
        self.ready_facts = facts;
        self
    }
    /// `ReadyFacts::default()` until `with_ready_facts` sets others.
    pub fn ready_facts(&self) -> &ReadyFacts {
        &self.ready_facts
    }
}
