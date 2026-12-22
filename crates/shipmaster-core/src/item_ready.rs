use crate::Refusal;

pub fn item_ready_session_refusal(_marker: &str) -> Refusal {
    Refusal::new("", "", "", "")
}
