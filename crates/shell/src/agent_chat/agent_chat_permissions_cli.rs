use crate::CommandProfileId;
use facet::Facet;
/// Select the rule profile used for this chat's subsequent tool calls.
#[derive(Debug, Facet)]
pub struct AgentChatPermissionsArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// A named profile or built-in:active to follow the workspace selection.
    #[facet(figue::named)]
    pub profile: CommandProfileId,
}
cloud_terrastodon_registry::register_thing!(AgentChatPermissionsArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatPermissionsArgs, ask_by_default: true, effects = [Write]);
