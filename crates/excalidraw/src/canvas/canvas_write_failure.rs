use super::CanvasDocument;
use std::fmt;

/// A failure after preparing a change for the managed drawing. Clipboard,
/// image decoding and other input errors never carry this context. Editors
/// must stop writing against this head and offer recovery or reload.
pub struct CanvasWriteFailure {
    proposed: Option<CanvasDocument>,
}

impl CanvasWriteFailure {
    pub(super) fn edit(document: CanvasDocument) -> Self {
        Self {
            proposed: Some(document),
        }
    }

    pub(super) fn history() -> Self {
        Self { proposed: None }
    }

    /// A failed insert or cut can be kept in a separate drawing. No scene
    /// changes are proposed by an unsuccessful history navigation.
    pub fn proposed(&self) -> Option<&CanvasDocument> {
        self.proposed.as_ref()
    }
}

impl fmt::Display for CanvasWriteFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.proposed {
            Some(_) => "Saving the canvas edit",
            None => "Changing canvas history",
        };
        f.write_str(message)
    }
}

impl fmt::Debug for CanvasWriteFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never format the full drawing into an error report.
        fmt::Display::fmt(self, f)
    }
}
