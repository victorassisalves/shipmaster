//! Item 052: the discovery card, the gate of a fresh start from Now.
use crate::{BranchFiles, ItemSource, ItemSpec, ItemTexts, Refusal, VcsRead};

/// One missing part of an item file's discovery card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DiscoveryGap {
    Unread,
    Section,
    Problem,
    Signal,
    Criteria,
}
impl DiscoveryGap {
    /// `unread`, `section`, `problem`, `signal` or `criteria`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Section => "section",
            Self::Problem => "problem",
            Self::Signal => "signal",
            Self::Criteria => "criteria",
        }
    }
    /// The text of Behavior's table.
    pub fn text(self) -> &'static str {
        match self {
            Self::Unread => "the item file cannot be read",
            Self::Section => "no ## Discovery card section",
            Self::Problem => "no Problem bullet with text under ## Discovery card",
            Self::Signal => "no Success signal bullet with text under ## Discovery card",
            Self::Criteria => "no numbered line under ## Acceptance criteria",
        }
    }
}

/// Item 052: the gaps of an item file's discovery card, and its count of numbered criteria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryCard {
    gaps: Vec<DiscoveryGap>,
    criteria: u32,
}
impl DiscoveryCard {
    /// The arguments come in the gaps' order. The gaps: `Section`, else `Problem` then
    /// `Signal`; then `Criteria` when 0.
    pub fn new(section: bool, problem: bool, signal: bool, criteria: u32) -> DiscoveryCard {
        let mut gaps = Vec::new();
        if !section {
            gaps.push(DiscoveryGap::Section);
        } else {
            if !problem {
                gaps.push(DiscoveryGap::Problem);
            }
            if !signal {
                gaps.push(DiscoveryGap::Signal);
            }
        }
        if criteria == 0 {
            gaps.push(DiscoveryGap::Criteria);
        }
        DiscoveryCard { gaps, criteria }
    }
    /// The one gap `Unread`, 0 criteria.
    pub fn unread() -> DiscoveryCard {
        DiscoveryCard {
            gaps: vec![DiscoveryGap::Unread],
            criteria: 0,
        }
    }
    pub fn gaps(&self) -> &[DiscoveryGap] {
        &self.gaps
    }
    pub fn criteria(&self) -> u32 {
        self.criteria
    }
    /// No gap.
    pub fn complete(&self) -> bool {
        self.gaps.is_empty()
    }
    /// The gaps' texts joined by `, `; empty when complete.
    pub fn text(&self) -> String {
        gaps_text(&self.gaps)
    }
}

/// The gaps' texts joined by `, `.
pub(crate) fn gaps_text(gaps: &[DiscoveryGap]) -> String {
    gaps.iter()
        .map(|gap| gap.text())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Item 052: the item spec a fresh start's sessions read (item 035's rule): the checkout's
/// with `base` `None`, the file at `base` with `Some`. `None` when the item cannot be loaded
/// or its branch named, or the start is not fresh. A branch check that fails, or a start file
/// that cannot be read, gives the checkout's spec with `DiscoveryCard::unread()`.
pub fn start_spec(
    items: &dyn ItemSource,
    vcs: &dyn VcsRead,
    files: &dyn BranchFiles,
    texts: &dyn ItemTexts,
    item: &str,
    base: Option<&str>,
) -> Option<ItemSpec> {
    let spec = items.load(item).ok()?;
    let (path, branch) = crate::item_branch(&spec).ok()?;
    let path = path.to_owned();
    if vcs.current_branch().is_ok_and(|current| current == branch) {
        return None;
    }
    match vcs.branch_exists(&branch) {
        Ok(true) => return None,
        Ok(false) => {}
        Err(_) => return Some(spec.with_card(DiscoveryCard::unread())),
    }
    let Some(base) = base else {
        return Some(spec);
    };
    let read = crate::file_at_base(files, base, &path)
        .ok()
        .and_then(|text| texts.load_text(&path, &text).ok());
    match read {
        Some(found) => Some(found),
        None => Some(spec.with_card(DiscoveryCard::unread())),
    }
}

/// Item 052: `orq run --queue`'s refusal for a gated project, before the item lock.
/// `None` when `spec.card()` is complete. `name` is the project's name in the queue file,
/// `file` the queue file's path.
pub fn card_refusal(spec: &ItemSpec, name: &str, file: &std::path::Path) -> Option<Refusal> {
    if spec.card().complete() {
        return None;
    }
    let id = spec.id();
    let path = match spec.path() {
        Some(path) => path.escape_debug().to_string(),
        None => format!("docs/items/item-{}-*.md", id.escape_debug()),
    };
    let name = name.escape_debug().to_string();
    let file = file.display().to_string().escape_debug().to_string();
    Some(Refusal::new(
        "shipmaster",
        &format!("item {} has no complete discovery card", id.escape_debug()),
        &format!(
            "projects.{name}.card_gate = true in {file}, so a fresh item starts only with a complete card; {path}: {}",
            spec.card().text()
        ),
        &format!(
            "write the missing parts in {path} and commit them, or set projects.{name}.card_gate = false in {file}, then run again"
        ),
    ))
}
