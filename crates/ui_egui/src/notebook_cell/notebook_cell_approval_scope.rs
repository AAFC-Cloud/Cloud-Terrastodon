use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationScope;

/// User-selectable grant tier when approving a Notebook write command inline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum NotebookCellApprovalScope {
    #[default]
    Once,
    ThisNotebook,
    AllNotebooks,
    Global,
}

impl NotebookCellApprovalScope {
    pub const ALL: [Self; 4] = [
        Self::Once,
        Self::ThisNotebook,
        Self::AllNotebooks,
        Self::Global,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Once => "Allow once (this cell)",
            Self::ThisNotebook => "This notebook [Human]",
            Self::AllNotebooks => "All notebooks [Human]",
            Self::Global => "Global [Human]",
        }
    }

    pub fn resolve(
        self,
        origin: ExecutionOrigin,
        notebook_id: &str,
        cell_id: &str,
    ) -> OperationAuthorizationScope {
        match self {
            Self::Once => OperationAuthorizationScope::Cell {
                cell_id: cell_id.to_owned(),
                origin,
            },
            Self::ThisNotebook => OperationAuthorizationScope::Notebook {
                notebook_id: notebook_id.to_owned(),
                origin,
            },
            Self::AllNotebooks => OperationAuthorizationScope::AllNotebooks(origin),
            Self::Global => OperationAuthorizationScope::GlobalForOrigin(origin),
        }
    }
}
