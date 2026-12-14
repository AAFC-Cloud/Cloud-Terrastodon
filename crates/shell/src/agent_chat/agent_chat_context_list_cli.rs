use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// List detached context drafts.
#[derive(Debug, Facet)]
pub struct AgentChatContextListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}

impl AgentChatContextListArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            rules.chats().snapshot(self.chat_id)?.edits.context_drafts,
        ))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextListArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextListArgs,
    ask_by_default: true,
    effects = [Read],
);
