use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatEventArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatEventCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatEventCommand {
    /// Read ordered chat changes since a revision.
    List(AgentChatEventListArgs),
    /// Wait for changes and return all new events.
    Watch(AgentChatEventWatchArgs),
}
impl AgentChatEventArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatEventCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatEventCommand::Watch(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatEventCommand::List(_a) => <Vec<ChatEvent> as Facet>::SHAPE,
            AgentChatEventCommand::Watch(_a) => <Vec<ChatEvent> as Facet>::SHAPE,
        }
    }
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        origin: cloud_terrastodon_execution::ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatEventCommand::List(a) => Ok(CliOutput::facet(
                store
                    .history(a.chat_id)?
                    .into_iter()
                    .filter(|event| event.revision > a.after)
                    .map(|event| event.visible_to(origin))
                    .collect::<Vec<_>>(),
            )),
            AgentChatEventCommand::Watch(a) => {
                let executor = executor.ok_or_else(|| eyre::eyre!("Executor required"))?;
                let mut after = a.after;
                loop {
                    let batch = store.watch(a.chat_id, after, executor).await?;
                    after += batch.len() as u64;
                    let output = CliOutput::facet(
                        batch
                            .into_iter()
                            .map(|e| e.visible_to(origin))
                            .collect::<Vec<_>>(),
                    );
                    if !crate::shell_stream::emit_events(&output, executor.cancellation())? {
                        return Ok(output);
                    }
                }
            }
        }
    }
}
