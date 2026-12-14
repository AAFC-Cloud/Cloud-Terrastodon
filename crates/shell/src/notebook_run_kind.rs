use facet::Facet;

/// What a Notebook run schedules.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum NotebookRunKind {
    /// Every eligible code cell in saved order.
    RunAll,
    /// One explicitly selected cell.
    Cell,
}

impl NotebookRunKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::RunAll => "Run all",
            Self::Cell => "Cell run",
        }
    }
}
