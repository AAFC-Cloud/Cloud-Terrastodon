use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eyre::Result;
use eyre::eyre;

/// User-selectable lifetime boundary for an inline Agent Chat permit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum AgentChatPermitScopeChoice {
    ToolCall,
    Turn,
    #[default]
    Thread,
    Global,
}

impl AgentChatPermitScopeChoice {
    pub(super) const ALL: [Self; 4] = [Self::ToolCall, Self::Turn, Self::Thread, Self::Global];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::ToolCall => "Single tool call",
            Self::Turn => "This turn",
            Self::Thread => "This thread",
            Self::Global => "Global",
        }
    }

    pub(super) fn resolve(
        self,
        context: &OperationAuthorizationScopeContext,
    ) -> Result<OperationAuthorizationScope> {
        match self {
            Self::Global => Ok(OperationAuthorizationScope::Global),
            Self::Thread => context
                .thread_id
                .clone()
                .map(OperationAuthorizationScope::Thread)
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
