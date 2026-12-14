use super::ChatFork;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Show the parent backlink of a forked chat.
#[derive(Debug, Facet)]
pub struct AgentChatForkShowArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}

impl AgentChatForkShowArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        let fork: Option<ChatFork> = rules.chats().snapshot(self.chat_id)?.edits.fork;
        Ok(CliOutput::facet(fork))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatForkShowArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatForkShowArgs,
    ask_by_default: true,
    effects = [Read],
);
