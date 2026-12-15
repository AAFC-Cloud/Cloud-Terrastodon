use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatMessageArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatMessageCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatMessageCommand {
    /// List delivered and pending messages, optionally after an absolute timestamp.
    List(AgentChatMessageListArgs),
}
impl AgentChatMessageArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatMessageCommand::List(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatMessageCommand::List(_a) => <Vec<ChatMessage> as Facet>::SHAPE,
        }
    }
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        _origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatMessageCommand::List(a) => Ok(CliOutput::facet({
                let chat = store.snapshot(a.chat_id)?;
                chat.messages
                    .into_iter()
                    .chain(chat.queue.into_iter().map(|q| q.message))
                    .filter(|m| a.after.is_none_or(|after| m.created_at > after))
                    .collect::<Vec<_>>()
            })),
        }
    }
}
