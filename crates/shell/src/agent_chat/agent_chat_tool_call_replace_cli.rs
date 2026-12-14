use super::ChatCallId;
use facet::Facet;

/// Replace an unvalidated shell proposal. The original model response stays in history.
#[derive(Debug, Facet)]
pub struct AgentChatToolCallReplaceArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    #[facet(figue::positional)]
    pub call: ChatCallId,
    #[facet(figue::positional)]
    pub expression: String,
    /// Expected chat revision.
    #[facet(figue::named)]
    pub revision: u64,
}
cloud_terrastodon_registry::register_thing!(AgentChatToolCallReplaceArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatToolCallReplaceArgs, ask_by_default: true, effects = [Write]);
