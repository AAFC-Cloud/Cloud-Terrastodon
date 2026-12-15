use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatToolArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatToolCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatToolCommand {
    /// List the advertised functions for this chat.
    List(AgentChatToolListArgs),
    /// Manage chat call records.
    Call(AgentChatToolCallArgs),
}
impl AgentChatToolArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatToolCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatToolCommand::Call(a) => a.prepare(),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatToolCommand::List(_a) => {
                <Vec<cloud_terrastodon_ollama_types::OllamaToolDefinition> as Facet>::SHAPE
            }
            AgentChatToolCommand::Call(_a) => _a.shape(),
        }
    }
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatToolCommand::List(a) => Ok(CliOutput::facet({
                store.snapshot(a.chat_id)?;
                ChatStore::tools(rules)?
            })),
            AgentChatToolCommand::Call(a) => a.invoke(rules, origin),
        }
    }
}
