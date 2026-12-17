use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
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
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let mut drafts = rules.chats().snapshot(self.chat_id)?.edits.drafts;
        if origin == ExecutionOrigin::Agent {
            drafts.retain(|d| {
                d.created_by.as_ref().is_some_and(|c| !c.is_human())
                    && d.message.author == ExecutionOrigin::Agent
            });
        }
        Ok(CliOutput::facet(drafts))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftListArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftListArgs,
    ask_by_default: true,
    effects = [Read],
);
