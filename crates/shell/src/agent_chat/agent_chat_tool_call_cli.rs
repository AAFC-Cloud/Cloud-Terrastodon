use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatToolCallArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatToolCallCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatToolCallCommand {
    /// List proposals, stage reviews, outcomes and exact replies.
    List(AgentChatToolCallListArgs),
    /// Inspect one tool call.
    Show(AgentChatToolCallShowArgs),
    /// Approve the specified pending execution or disclosure.
    Approve(AgentChatToolCallApproveArgs),
    /// Deny the specified pending execution or disclosure.
    Deny(AgentChatToolCallDenyArgs),
    /// Change a proposed expression before validation.
    Replace(AgentChatToolCallReplaceArgs),
}
impl AgentChatToolCallArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatToolCallCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatToolCallCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentChatToolCallCommand::Approve(a) => AgentShellCommand::for_args(a),
            AgentChatToolCallCommand::Deny(a) => AgentShellCommand::for_args(a),
            AgentChatToolCallCommand::Replace(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatToolCallCommand::List(_a) => <Vec<ChatToolCall> as Facet>::SHAPE,
            AgentChatToolCallCommand::Show(_a) => <ChatToolCall as Facet>::SHAPE,
            AgentChatToolCallCommand::Approve(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatToolCallCommand::Deny(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatToolCallCommand::Replace(_) => <ChatStatus as Facet>::SHAPE,
        }
    }
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatToolCallCommand::Replace(a) => Ok(CliOutput::facet(
                store
                    .append(
                        a.chat_id,
                        Some(a.revision),
                        origin,
                        ChatChange::Progress(ChatProgress::Replaced {
                            call: a.call,
                            expression: a.expression,
                        }),
                    )?
                    .status,
            )),
            AgentChatToolCallCommand::List(a) => Ok(CliOutput::facet(
                store.snapshot(a.chat_id)?.visible_to(origin).calls,
            )),
            AgentChatToolCallCommand::Show(a) => Ok(CliOutput::facet(
                store
                    .snapshot(a.chat_id)?
                    .visible_to(origin)
                    .call(a.call)?
                    .clone(),
            )),
            AgentChatToolCallCommand::Approve(a) => Ok(CliOutput::facet(
                store
                    .append(
                        a.chat_id,
                        None,
                        origin,
                        ChatChange::Progress(ChatProgress::Decision {
                            call: a.call,
                            revision: a.revision,
                            allow: true,
                        }),
                    )?
                    .status,
            )),
            AgentChatToolCallCommand::Deny(a) => Ok(CliOutput::facet(
                store
                    .append(
                        a.chat_id,
                        None,
                        origin,
                        ChatChange::Progress(ChatProgress::Decision {
                            call: a.call,
                            revision: a.revision,
                            allow: false,
                        }),
                    )?
                    .status,
            )),
        }
    }
}
