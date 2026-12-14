use super::ChatChange;
use crate::AgentChatThreadId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use facet::Facet;
use jiff::Timestamp;

tokio::task_local! {
    pub(super) static CALLER: Option<OperationAuthorizationScopeContext>;
}

#[derive(Debug, Clone, Facet)]
pub struct ChatEvent {
    pub schema_version: u32,
    pub chat_id: AgentChatThreadId,
    pub revision: u64,
    pub timestamp: Timestamp,
    pub actor: ExecutionOrigin,
    /// Captured outside the editable model messages. Never used to confer permission.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub caller: Option<OperationAuthorizationScopeContext>,
    pub change: ChatChange,
}
impl ChatEvent {
    pub(super) fn caller() -> Option<OperationAuthorizationScopeContext> {
        CALLER
            .try_with(Clone::clone)
            .ok()
            .flatten()
            .filter(|scope| *scope != Default::default())
    }
    pub(super) fn visible_to(mut self, origin: ExecutionOrigin) -> Self {
        if origin == ExecutionOrigin::Agent
            && matches!(
                self.change,
                ChatChange::Progress(
                    super::ChatProgress::Bound(_) | super::ChatProgress::Revalidated(_)
                )
            )
        {
            self.change = ChatChange::Progress(super::ChatProgress::PrivateBinding);
        }
        if origin == ExecutionOrigin::Agent
            && let ChatChange::Progress(
                super::ChatProgress::Finished(outcome)
                | super::ChatProgress::Limited { outcome, .. },
            ) = &mut self.change
        {
            outcome.restrict("Local result omitted. See the corresponding model reply.");
        }
        self
    }
    // Version 4 adds per-chat configuration and suspended concrete stages.
    // Version 3 allows the per-chat sharing override to be absent. Version 2
    // always recorded a number, which decodes as an explicit override.
    pub const VERSION: u32 = 4;

    pub(super) fn supported_schema(&self) -> bool {
        matches!(self.schema_version, 2 | 3 | Self::VERSION)
    }
}
