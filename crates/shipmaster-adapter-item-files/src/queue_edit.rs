//! Item 152: byte-preserving queue edits and file replacement.
use shipmaster_core::QueueList;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueMove {
    pub text: String,
    pub from: Option<QueueList>,
    pub position: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    NoNow,
    Unchecked(String),
}

#[derive(Debug)]
pub enum ReplaceError {
    Changed,
    Failed(String),
}

pub fn move_to_now(_text: &str, _project: &str, _item: &str) -> Result<QueueMove, MoveError> {
    Err(MoveError::Unchecked("not built yet".into()))
}

pub fn replace_file(
    _file: &Path,
    _read: &[u8],
    _new: &[u8],
    _before_rename: &mut dyn FnMut(),
) -> Result<(), ReplaceError> {
    Err(ReplaceError::Failed("not built yet".into()))
}
