use super::AgentChatDraftCancelArgs;
use super::AgentChatDraftCreateArgs;
use super::AgentChatDraftDequeueArgs;
use super::AgentChatDraftEditArgs;
use super::AgentChatDraftListArgs;
use super::AgentChatDraftQueueArgs;
use super::AgentChatDraftRemoveArgs;
use super::AgentChatDraftReorderArgs;
use super::ChatDraft;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::agent_chat::ChatStatus;
use crate::agent_chat::QueuedMessage;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Compose, revise, and schedule messages that are not part of the active context.
#[derive(Debug, Facet)]
pub struct AgentChatDraftArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatDraftCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatDraftCommand {
    /// List durable drafts without delivering them.
    List(AgentChatDraftListArgs),
    /// Compose a new draft message.
    Create(AgentChatDraftCreateArgs),
    /// Revise a draft against the revision the editor read.
    Edit(AgentChatDraftEditArgs),
    /// Discard a draft.
    Remove(AgentChatDraftRemoveArgs),
    /// Make a draft eligible for delivery at an explicit queue position.
    Queue(AgentChatDraftQueueArgs),
    /// Move a queued message back into drafts so later messages can proceed.
    Dequeue(AgentChatDraftDequeueArgs),
    /// Set the exact delivery order of queued messages.
    Reorder(AgentChatDraftReorderArgs),
    /// Prevent a queued message from being delivered.
    Cancel(AgentChatDraftCancelArgs),
}

impl AgentChatDraftArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatDraftCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Create(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Edit(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Remove(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Queue(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Dequeue(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Reorder(a) => AgentShellCommand::for_args(a),
            AgentChatDraftCommand::Cancel(a) => AgentShellCommand::for_args(a),
        }
    }

    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatDraftCommand::List(_) => <Vec<ChatDraft> as Facet>::SHAPE,
            AgentChatDraftCommand::Create(_) => <ChatDraft as Facet>::SHAPE,
            AgentChatDraftCommand::Edit(_) => <ChatDraft as Facet>::SHAPE,
            AgentChatDraftCommand::Remove(_) => <ChatDraft as Facet>::SHAPE,
            AgentChatDraftCommand::Queue(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatDraftCommand::Dequeue(_) => <ChatDraft as Facet>::SHAPE,
            AgentChatDraftCommand::Reorder(_) => <Vec<QueuedMessage> as Facet>::SHAPE,
            AgentChatDraftCommand::Cancel(_) => <ChatStatus as Facet>::SHAPE,
        }
    }

    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&CloudTerrastodonExecutor>,
    ) -> Result<CliOutput> {
        match self.command {
            AgentChatDraftCommand::List(a) => a.invoke(rules, origin),
            AgentChatDraftCommand::Create(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatDraftCommand::Edit(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatDraftCommand::Remove(a) => a.invoke(rules, origin),
            AgentChatDraftCommand::Queue(a) => a.invoke(rules, origin),
            AgentChatDraftCommand::Dequeue(a) => a.invoke(rules, origin),
            AgentChatDraftCommand::Reorder(a) => a.invoke(rules, origin),
            AgentChatDraftCommand::Cancel(a) => a.invoke(rules, origin),
        }
    }
}
