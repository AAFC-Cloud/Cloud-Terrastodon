use crate::ExecutionOrigin;
use crate::OperationAuthorizationScopeContext;
use cloud_terrastodon_registry::FunctionKind;
use cloud_terrastodon_registry::FunctionTraitContract;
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

cloud_terrastodon_registry::register_fn_ref!(
    CallerPrincipal => Option<String>,
    kind = FunctionKind::Projection,
    label = "chat_id",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = |caller: &CallerPrincipal| caller.chat_id().map(str::to_owned),
);

cloud_terrastodon_registry::register_fn_ref!(
    CallerPrincipal => Option<String>,
    kind = FunctionKind::Projection,
    label = "notebook_id",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = |caller: &CallerPrincipal| caller.notebook_id().map(str::to_owned),
);

cloud_terrastodon_registry::register_fn_ref!(
    CallerPrincipal => ExecutionOrigin,
    kind = FunctionKind::Projection,
    label = "origin",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = CallerPrincipal::origin,
);

cloud_terrastodon_registry::register_fn_ref!(
    CallerPrincipal => bool,
    kind = FunctionKind::Projection,
    label = "is_human",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = CallerPrincipal::is_human,
);

impl CallerPrincipal {
    pub fn from_scope(
        origin: ExecutionOrigin,
        context: &OperationAuthorizationScopeContext,
    ) -> Self {
        match origin {
            ExecutionOrigin::User => match (&context.notebook_id, &context.cell_id) {
                (Some(n), Some(c)) => CallerPrincipal::NotebookCell {
                    notebook_id: n.clone(),
                    cell_id: c.clone(),
                    origin,
                    chat_id: context.thread_id.clone(),
                },
                _ => CallerPrincipal::Human,
            },
            ExecutionOrigin::Agent => context
                .thread_id
                .clone()
                .map_or(CallerPrincipal::AnonymousAgent, |chat_id| {
                    CallerPrincipal::AgentChat { chat_id }
                }),
        }
    }

    /// A local cell can opt into agent restrictions without regaining host authority.
    pub fn can_transition_to(&self, target: &Self) -> bool {
        self == target
            || matches!(self, Self::Human)
            || matches!(
                self,
                Self::NotebookCell {
                    origin: ExecutionOrigin::User,
                    chat_id: None,
                    ..
                }
            ) && match target {
                Self::AnonymousAgent | Self::AgentChat { .. } => true,
                Self::NotebookCell {
                    origin: ExecutionOrigin::Agent,
                    notebook_id,
                    cell_id,
                    ..
                } => {
                    matches!(self, Self::NotebookCell { notebook_id: n, cell_id: c, .. } if n == notebook_id && c == cell_id)
                }
                _ => false,
            }
    }

    pub fn is_human(&self) -> bool {
        // A locally launched user cell can opt into agent restrictions. Only
        // Human itself may authorize reviews or edit policy.
        matches!(
            self,
            Self::Human
                | Self::NotebookCell {
                    origin: ExecutionOrigin::User,
                    chat_id: None,
                    ..
                }
        )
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
