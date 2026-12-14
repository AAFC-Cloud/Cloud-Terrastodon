use facet::Facet;
/// Get the chat bound to this shell execution.
#[derive(Debug, Facet)]
pub struct AgentChatCurrentArgs {}
cloud_terrastodon_registry::register_thing!(AgentChatCurrentArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatCurrentArgs, ask_by_default: true, effects = [Read]);
