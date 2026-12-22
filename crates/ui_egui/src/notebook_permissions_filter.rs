use crate::notebook_permissions_row::NotebookPermissionsRow;

/// Profile previews and scoped grants answer different permission questions.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum NotebookPermissionsFilter {
    #[default]
    All,
    Granted,
    SavedGrants,
}

impl NotebookPermissionsFilter {
    pub fn includes(self, row: &NotebookPermissionsRow) -> bool {
        match self {
            Self::All => true,
            Self::Granted => row.granted,
            Self::SavedGrants => row.permit_id.is_some(),
        }
    }
}
