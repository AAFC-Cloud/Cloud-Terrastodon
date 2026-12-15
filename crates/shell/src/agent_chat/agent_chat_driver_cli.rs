use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatDriverArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatDriverCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatDriverCommand {
    /// Start a headless driver until paused or cancelled.
    Start(AgentChatDriverStartArgs),
    /// Show the notebook assigned to advance this chat.
    Show(AgentChatDriverShowArgs),
    /// Give a notebook exclusive responsibility for advancing this chat.
    Set(AgentChatDriverSetArgs),
    /// Release a notebook assignment for manual or GUI execution.
    Reset(AgentChatDriverResetArgs),
}
impl AgentChatDriverArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatDriverCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentChatDriverCommand::Start(a) => AgentShellCommand::for_args(a),
            AgentChatDriverCommand::Set(a) => AgentShellCommand::for_args(a),
            AgentChatDriverCommand::Reset(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatDriverCommand::Show(_a) => <Option<crate::NotebookId> as Facet>::SHAPE,
            AgentChatDriverCommand::Start(_) => <ChatDriverStatus as Facet>::SHAPE,
            AgentChatDriverCommand::Set(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatDriverCommand::Reset(_a) => <ChatStatus as Facet>::SHAPE,
        }
    }
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatDriverCommand::Start(a) => {
                Ok(CliOutput::facet(a.start(&store, origin).await?))
            }
            AgentChatDriverCommand::Show(a) => {
                Ok(CliOutput::facet(store.snapshot(a.chat_id)?.driver))
            }
            AgentChatDriverCommand::Set(a) => Ok(CliOutput::facet(
                store
                    .append(
                        a.chat_id,
                        None,
                        origin,
                        ChatChange::Driver(Some(a.notebook)),
                    )?
                    .status,
            )),
            AgentChatDriverCommand::Reset(a) => Ok(CliOutput::facet(
                store
                    .append(a.chat_id, None, origin, ChatChange::Driver(None))?
                    .status,
            )),
        }
    }
}
