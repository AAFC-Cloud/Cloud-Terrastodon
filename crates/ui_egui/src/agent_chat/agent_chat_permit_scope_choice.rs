use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

/// User-selectable lifetime boundary for an inline Agent Chat permit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatPermitScopeChoice {
    /// Apply only to the current tool call.
    ToolCall,
    /// Apply for the remainder of the current assistant turn.
    Turn,
    /// Apply within the active notebook or thread.
    #[default]
    Thread,
    /// Apply across all Agent notebooks.
    AllNotebooks,
    /// Apply globally across every session.
    Global,
}

impl AgentChatPermitScopeChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::ToolCall),
            1 => Some(Self::Turn),
            2 => Some(Self::Thread),
            3 => Some(Self::AllNotebooks),
            4 => Some(Self::Global),
            _ => None,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::ToolCall => "Single tool call",
            Self::Turn => "This turn",
            Self::Thread => "This notebook",
            Self::AllNotebooks => "All notebooks (Agent)",
            Self::Global => "Global",
        }
    }

    pub(super) fn resolve(
        self,
        context: &OperationAuthorizationScopeContext,
    ) -> Result<OperationAuthorizationScope> {
        match self {
            Self::Global => Ok(OperationAuthorizationScope::Global),
            Self::AllNotebooks => Ok(OperationAuthorizationScope::AllNotebooks(
                ExecutionOrigin::Agent,
            )),
            Self::Thread => context
                .effective_notebook_id()
                .map(|id| OperationAuthorizationScope::Thread(id.to_owned()))
                .ok_or_else(|| eyre!("thread scope requires an active Agent Chat thread")),
            Self::Turn => context
                .turn_id
                .clone()
                .map(OperationAuthorizationScope::Turn)
                .ok_or_else(|| eyre!("turn scope requires an active Agent Chat turn")),
            Self::ToolCall => context
                .tool_call_id
                .clone()
                .map(OperationAuthorizationScope::ToolCall)
                .ok_or_else(|| eyre!("tool-call scope requires an active tool call")),
        }
    }
}
