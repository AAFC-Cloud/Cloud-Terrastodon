use crate::AgentChatThreadId;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatContextUsageArgs {
    #[facet(figue::positional)]
    pub chat_id: AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatContextUsageArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatContextUsageArgs,ask_by_default:true,effects=[Read]);
