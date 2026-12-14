use super::ChatCallId;
use facet::Facet;
/// Approve the specified pending execution or disclosure.
#[derive(Debug, Facet)]
pub struct AgentChatToolCallApproveArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Tool call ID.
    #[facet(figue::positional)]
    pub call: ChatCallId,
    /// Revision identifying the pending gate.
    #[facet(figue::named)]
    pub revision: u64,
}
cloud_terrastodon_registry::register_thing!(AgentChatToolCallApproveArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatToolCallApproveArgs, ask_by_default: true, effects = [Write]);
