use crate::ExecutionOrigin;
use crate::OperationAuthorizationScopeContext;
use facet::Facet;
use std::fmt;

/// Lifetime, hierarchy tier, and principal boundary over which an authorization
/// decision applies.
///
/// Three persistent tiers govern notebooks and agents with strict Human-vs-Agent
/// separation:
/// - [`Self::Global`] / [`Self::GlobalForOrigin`]
/// - [`Self::AllNotebooks`]
/// - [`Self::Notebook`] (with legacy [`Self::Thread`] normalized to
///   `Notebook { notebook_id, origin: ExecutionOrigin::Agent }`)
///
/// Ephemeral scopes ([`Self::Cell`], [`Self::Turn`], [`Self::ToolCall`]) stay in
/// memory for the active execution only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationScope {
    Global,
    GlobalForOrigin(ExecutionOrigin),
    AllNotebooks(ExecutionOrigin),
    Notebook {
        notebook_id: String,
        origin: ExecutionOrigin,
    },
    Thread(String),
    Cell {
        cell_id: String,
        origin: ExecutionOrigin,
    },
    Turn(String),
    ToolCall(String),
}

impl OperationAuthorizationScope {
    /// Return whether decisions at this scope should be persisted to disk.
    pub fn is_persistent(&self) -> bool {
        matches!(
            self,
            Self::Global
                | Self::GlobalForOrigin(_)
                | Self::AllNotebooks(_)
                | Self::Notebook { .. }
                | Self::Thread(_)
        )
    }

    /// Return the principal bound to this scope when actor-separated.
    ///
    /// Legacy [`Self::Thread`] scopes belong to [`ExecutionOrigin::Agent`].
    pub fn principal(&self) -> Option<ExecutionOrigin> {
        match self {
            Self::GlobalForOrigin(origin)
            | Self::AllNotebooks(origin)
            | Self::Notebook { origin, .. }
            | Self::Cell { origin, .. } => Some(*origin),
            Self::Thread(_) => Some(ExecutionOrigin::Agent),
            Self::Global | Self::Turn(_) | Self::ToolCall(_) => None,
        }
    }

    /// Normalize legacy [`Self::Thread`] scopes loaded from older decision logs
    /// onto [`Self::Notebook`] bound to [`ExecutionOrigin::Agent`].
    pub fn normalize_legacy(self) -> Self {
        match self {
            Self::Thread(notebook_id) => Self::Notebook {
                notebook_id,
                origin: ExecutionOrigin::Agent,
            },
            other => other,
        }
    }

    /// Concise tier label for UI permissions tables and scope summaries.
    pub const fn tier_label(&self) -> &'static str {
        match self {
            Self::Global | Self::GlobalForOrigin(_) => "Global",
            Self::AllNotebooks(_) => "All notebooks",
            Self::Notebook { .. } | Self::Thread(_) => "This notebook",
            Self::Cell { .. } => "This cell",
            Self::Turn(_) => "This turn",
            Self::ToolCall(_) => "Single tool call",
        }
    }

    /// Return whether this scope's structural identifiers match `context`,
    /// independent of principal filtering.
    pub fn matches(&self, context: &OperationAuthorizationScopeContext) -> bool {
        match self {
            Self::Global | Self::GlobalForOrigin(_) => true,
            Self::AllNotebooks(_) => context.effective_notebook_id().is_some(),
            Self::Notebook { notebook_id, .. } | Self::Thread(notebook_id) => {
                context.effective_notebook_id() == Some(notebook_id.as_str())
            }
            Self::Cell { cell_id, .. } => context.cell_id.as_deref() == Some(cell_id.as_str()),
            Self::Turn(id) => context.turn_id.as_deref() == Some(id.as_str()),
            Self::ToolCall(id) => context.tool_call_id.as_deref() == Some(id.as_str()),
        }
    }

    /// Return whether this scope applies to both `origin` and `context`,
    /// enforcing strict Human-vs-Agent separation on principal-bound tiers.
    pub fn matches_for_origin(
        &self,
        origin: ExecutionOrigin,
        context: &OperationAuthorizationScopeContext,
    ) -> bool {
        if let Some(bound_origin) = self.principal()
            && bound_origin != origin
        {
            return false;
        }
        self.matches(context)
    }
}

impl fmt::Display for OperationAuthorizationScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Global => f.write_str("global"),
            Self::GlobalForOrigin(origin) => write!(f, "global:{origin}"),
            Self::AllNotebooks(origin) => write!(f, "all-notebooks:{origin}"),
            Self::Notebook {
                notebook_id,
                origin,
            } => write!(f, "notebook:{notebook_id}:{origin}"),
            Self::Thread(id) => write!(f, "thread:{id}"),
            Self::Cell { cell_id, origin } => write!(f, "cell:{cell_id}:{origin}"),
            Self::Turn(id) => write!(f, "turn:{id}"),
            Self::ToolCall(id) => write!(f, "tool-call:{id}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationScope);

#[cfg(test)]
mod tests {
    use super::OperationAuthorizationScope;
    use crate::ExecutionOrigin;
    use crate::OperationAuthorizationScopeContext;

    #[test]
    fn distinguishes_persistent_and_ephemeral_scopes() {
        assert!(OperationAuthorizationScope::Global.is_persistent());
        assert!(OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User).is_persistent());
        assert!(OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent).is_persistent());
        assert!(
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .is_persistent()
        );
        assert!(OperationAuthorizationScope::Thread("thread-1".to_owned()).is_persistent());
        assert!(
            !OperationAuthorizationScope::Cell {
                cell_id: "cell-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .is_persistent()
        );
        assert!(!OperationAuthorizationScope::Turn("turn-1".to_owned()).is_persistent());
        assert!(!OperationAuthorizationScope::ToolCall("call-1".to_owned()).is_persistent());
    }

    #[test]
    fn matches_scope_against_ambient_context_and_separates_principals() {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("nb-1")
            .with_cell_id("cell-7")
            .with_thread_id("nb-1")
            .with_turn_id("turn-2")
            .with_tool_call_id("call-3");

        assert!(OperationAuthorizationScope::Global.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(OperationAuthorizationScope::Global.matches_for_origin(ExecutionOrigin::Agent, &context));

        let user_global = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User);
        assert!(user_global.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_global.matches_for_origin(ExecutionOrigin::Agent, &context));

        let all_agent = OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent);
        assert!(all_agent.matches_for_origin(ExecutionOrigin::Agent, &context));
        assert!(!all_agent.matches_for_origin(ExecutionOrigin::User, &context));

        let user_nb = OperationAuthorizationScope::Notebook {
            notebook_id: "nb-1".to_owned(),
            origin: ExecutionOrigin::User,
        };
        assert!(user_nb.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_nb.matches_for_origin(ExecutionOrigin::Agent, &context));

        let legacy_thread = OperationAuthorizationScope::Thread("nb-1".to_owned());
        assert!(legacy_thread.matches_for_origin(ExecutionOrigin::Agent, &context));
        assert!(!legacy_thread.matches_for_origin(ExecutionOrigin::User, &context));
        assert_eq!(
            legacy_thread.normalize_legacy(),
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::Agent,
            }
        );

        let user_cell = OperationAuthorizationScope::Cell {
            cell_id: "cell-7".to_owned(),
            origin: ExecutionOrigin::User,
        };
        assert!(user_cell.matches_for_origin(ExecutionOrigin::User, &context));
        assert!(!user_cell.matches_for_origin(ExecutionOrigin::Agent, &context));

        assert!(OperationAuthorizationScope::Turn("turn-2".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::Turn("turn-other".to_owned()).matches(&context));
        assert!(OperationAuthorizationScope::ToolCall("call-3".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::ToolCall("call-other".to_owned()).matches(&context));

        let empty = OperationAuthorizationScopeContext::default();
        assert!(OperationAuthorizationScope::Global.matches(&empty));
        assert!(!all_agent.matches_for_origin(ExecutionOrigin::Agent, &empty));
        assert!(!user_nb.matches_for_origin(ExecutionOrigin::User, &empty));
        assert!(!user_cell.matches_for_origin(ExecutionOrigin::User, &empty));
    }

    #[test]
    fn formats_scopes_for_diagnostics() {
        assert_eq!(OperationAuthorizationScope::Global.to_string(), "global");
        assert_eq!(
            OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User).to_string(),
            "global:user"
        );
        assert_eq!(
            OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent).to_string(),
            "all-notebooks:agent"
        );
        assert_eq!(
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .to_string(),
            "notebook:nb-1:user"
        );
        assert_eq!(
            OperationAuthorizationScope::Thread("abc".to_owned()).to_string(),
            "thread:abc"
        );
        assert_eq!(
            OperationAuthorizationScope::Cell {
                cell_id: "c1".to_owned(),
                origin: ExecutionOrigin::User,
            }
            .to_string(),
            "cell:c1:user"
        );
        assert_eq!(
            OperationAuthorizationScope::Turn("def".to_owned()).to_string(),
            "turn:def"
        );
        assert_eq!(
            OperationAuthorizationScope::ToolCall("ghi".to_owned()).to_string(),
            "tool-call:ghi"
        );
    }
}
