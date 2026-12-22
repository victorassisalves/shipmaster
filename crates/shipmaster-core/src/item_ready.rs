//! Item 154: the parts of `shipmaster item ready` (item 106) that land before its command.
use crate::{Refusal, RefusalCode};

/// `shipmaster item ready` inside an agent session that shipmaster started (item 106).
pub fn item_ready_session_refusal(marker: &str) -> Refusal {
    Refusal::new(
        "shipmaster",
        "shipmaster item ready does not run inside an agent session that shipmaster started",
        &format!(
            "{marker} or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person"
        ),
        &format!(
            "run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset {marker} ORQ_SESSION, then run shipmaster item ready again"
        ),
    )
    .with_kind(RefusalCode::ItemInAgentSession)
}

/// Item 106: the document `shipmaster item ready --json` prints.
pub const ITEM_READY_SCHEMA: &str = "shipmaster-item-ready";
pub const ITEM_READY_VERSION: u32 = 1;
