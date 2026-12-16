use crate::ExecutionOrigin;
use facet::Facet;

/// Authenticated identity for an invocation. Anonymous agents have no owner identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CallerPrincipal {
    Human,
    AgentChat {
        chat_id: String,
    },
    NotebookCell {
        notebook_id: String,
        cell_id: String,
        origin: ExecutionOrigin,
        #[facet(default)]
        chat_id: Option<String>,
    },
    AnonymousAgent,
}

impl CallerPrincipal {
    pub fn is_human(&self) -> bool {
        self.origin() == ExecutionOrigin::User
    }

    pub fn origin(&self) -> ExecutionOrigin {
        match self {
            Self::Human => ExecutionOrigin::User,
            Self::NotebookCell { origin, .. } => *origin,
            _ => ExecutionOrigin::Agent,
        }
    }

    pub fn chat_id(&self) -> Option<&str> {
        match self {
            Self::AgentChat { chat_id } => Some(chat_id),
            Self::NotebookCell { chat_id, .. } => chat_id.as_deref(),
            _ => None,
        }
    }

    pub fn notebook_id(&self) -> Option<&str> {
        if let Self::NotebookCell { notebook_id, .. } = self {
            Some(notebook_id)
        } else {
            None
        }
    }

    pub fn cell_id(&self) -> Option<&str> {
        if let Self::NotebookCell { cell_id, .. } = self {
            Some(cell_id)
        } else {
            None
        }
    }
}

cloud_terrastodon_registry::register_thing!(CallerPrincipal);
