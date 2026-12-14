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
pub(crate) enum AgentChatPermitScopeChoice {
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
    CellRun,
    Cell,
    Expression,
    Session,
}

impl AgentChatPermitScopeChoice {
    pub(crate) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::ToolCall),
            1 => Some(Self::Turn),
            2 => Some(Self::Thread),
            3 => Some(Self::AllNotebooks),
            4 => Some(Self::Global),
            5 => Some(Self::CellRun),
            6 => Some(Self::Cell),
            7 => Some(Self::Expression),
            8 => Some(Self::Session),
            _ => None,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::ToolCall => "Single tool call",
            Self::Turn => "This turn",
            Self::Thread => "This notebook",
            Self::AllNotebooks => "All notebooks",
            Self::Global => "Global",
            Self::CellRun => "This cell run",
            Self::Cell => "This cell",
            Self::Expression => "This cell with unchanged source",
            Self::Session => "This application session",
        }
    }

    pub(crate) fn resolve(
        self,
        context: &OperationAuthorizationScopeContext,
    ) -> Result<OperationAuthorizationScope> {
        self.resolve_for(context, ExecutionOrigin::Agent)
    }

    pub(crate) fn resolve_for(
        self,
        context: &OperationAuthorizationScopeContext,
        origin: ExecutionOrigin,
    ) -> Result<OperationAuthorizationScope> {
        match self {
            Self::CellRun => OperationAuthorizationScope::cell_run(context, origin),
            Self::Cell | Self::Expression => {
                OperationAuthorizationScope::cell(context, origin, self == Self::Expression)
            }
            Self::Session => Ok(OperationAuthorizationScope::Session(origin)),
            Self::Global => Ok(OperationAuthorizationScope::GlobalForOrigin(origin)),
            Self::AllNotebooks => Ok(OperationAuthorizationScope::AllNotebooks(origin)),
            Self::Thread => context
                .effective_notebook_id()
                .map(|id| match origin {
                    ExecutionOrigin::Agent => OperationAuthorizationScope::Thread(id.to_owned()),
                    ExecutionOrigin::User => OperationAuthorizationScope::Notebook {
                        notebook_id: id.to_owned(),
                        origin,
                    },
                })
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
