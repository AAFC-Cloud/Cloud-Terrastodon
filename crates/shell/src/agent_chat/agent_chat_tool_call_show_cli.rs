use super::ChatCallId;
use facet::Facet;
/// Inspect one tool call.
#[derive(Debug, Facet)]
pub struct AgentChatToolCallShowArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Tool call ID.
    #[facet(figue::positional)]
    pub call: ChatCallId,
}
cloud_terrastodon_registry::register_thing!(AgentChatToolCallShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatToolCallShowArgs, ask_by_default: true, effects = [Read]);
