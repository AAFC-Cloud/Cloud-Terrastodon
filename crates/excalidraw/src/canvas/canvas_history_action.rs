use super::CanvasRevision;
use facet::Facet;

/// Restore is an ordinary undoable step. It can target an abandoned branch.
#[derive(Debug, Clone, Copy, Facet, PartialEq, Eq)]
#[repr(u8)]
pub enum CanvasHistoryAction {
    Undo,
    Redo,
    Restore(u64),
}

impl CanvasHistoryAction {
    /// A queued shortcut must resolve against the head after earlier edits.
    /// Restore can also target an abandoned branch. The store checks the ID.
    pub fn target(self, current: &CanvasRevision) -> Result<u64, &'static str> {
        match self {
            Self::Undo => current.undo.ok_or("Nothing to undo"),
            Self::Redo => current.redo.ok_or("Nothing to redo"),
            Self::Restore(number) => Ok(number),
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasHistoryAction);
