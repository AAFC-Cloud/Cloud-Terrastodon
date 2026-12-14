use facet::Facet;
/// List durable chats in this profile.
#[derive(Debug, Facet)]
pub struct AgentChatListArgs {}
cloud_terrastodon_registry::register_thing!(AgentChatListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatListArgs, ask_by_default: true, effects = [Read]);
