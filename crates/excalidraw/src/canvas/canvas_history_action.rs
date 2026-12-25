use facet::Facet;

/// Restore is an ordinary undoable step. It can target an abandoned branch.
#[derive(Debug, Clone, Copy, Facet, PartialEq, Eq)]
#[repr(u8)]
pub enum CanvasHistoryAction {
    Undo,
    Redo,
    Restore(u64),
}

cloud_terrastodon_registry::register_thing!(CanvasHistoryAction);
