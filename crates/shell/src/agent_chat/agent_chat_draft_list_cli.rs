use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// List durable drafts without delivering them.
#[derive(Debug, Facet)]
pub struct AgentChatDraftListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}

impl AgentChatDraftListArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            rules.chats().snapshot(self.chat_id)?.edits.drafts,
        ))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftListArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftListArgs,
    ask_by_default: true,
    effects = [Read],
);
