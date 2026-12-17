use super::super::ChatLimits;
use super::super::ChatUsage;
use super::AgentChatContextAutoMeterArgs;
use super::AgentChatContextCommitArgs;
use super::AgentChatContextCreateArgs;
use super::AgentChatContextDiffArgs;
use super::AgentChatContextEditArgs;
use super::AgentChatContextExportArgs;
use super::AgentChatContextImportArgs;
use super::AgentChatContextListArgs;
use super::AgentChatContextRemoveArgs;
use super::AgentChatContextShowArgs;
use super::AgentChatContextUsageArgs;
use super::ChatContextCommit;
use super::ChatContextDiff;
use super::ChatContextDocument;
use super::ChatContextDraft;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Inspect, edit, and commit detached snapshots of the model context.
#[derive(Debug, Facet)]
pub struct AgentChatContextArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatContextCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatContextCommand {
    /// Configure automatic context usage reminders for this chat.
    AutoMeter(AgentChatContextAutoMeterArgs),
    /// Show active context, model maximum and remaining tokens.
    Usage(AgentChatContextUsageArgs),
    /// Capture the active context at a revision without attaching to later activity.
    Create(AgentChatContextCreateArgs),
    /// Edit messages in a detached context.
    Edit(AgentChatContextEditArgs),
    /// List detached context drafts.
    List(AgentChatContextListArgs),
    /// Show one detached context draft.
    Show(AgentChatContextShowArgs),
    /// Compare a draft with the active context.
    Diff(AgentChatContextDiffArgs),
    /// Validate and publish a draft as the exact active context.
    Commit(AgentChatContextCommitArgs),
    /// Create a draft from a structured document.
    Import(AgentChatContextImportArgs),
    /// Export a draft as a structured document.
    Export(AgentChatContextExportArgs),
    /// Discard a context draft.
    Remove(AgentChatContextRemoveArgs),
}

impl AgentChatContextArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatContextCommand::Usage(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::AutoMeter(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Create(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Edit(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Diff(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Commit(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Import(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Export(a) => AgentShellCommand::for_args(a),
            AgentChatContextCommand::Remove(a) => AgentShellCommand::for_args(a),
        }
    }

    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatContextCommand::Usage(_) => ChatUsage::SHAPE,
            AgentChatContextCommand::AutoMeter(_) => ChatLimits::SHAPE,
            AgentChatContextCommand::Create(_) => <ChatContextDraft as Facet>::SHAPE,
            AgentChatContextCommand::Edit(_) => <ChatContextDraft as Facet>::SHAPE,
            AgentChatContextCommand::List(_) => <Vec<ChatContextDraft> as Facet>::SHAPE,
            AgentChatContextCommand::Show(_) => <ChatContextDraft as Facet>::SHAPE,
            AgentChatContextCommand::Diff(_) => <ChatContextDiff as Facet>::SHAPE,
            AgentChatContextCommand::Commit(_) => <ChatContextCommit as Facet>::SHAPE,
            AgentChatContextCommand::Import(_) => <ChatContextDraft as Facet>::SHAPE,
            AgentChatContextCommand::Export(_) => <ChatContextDocument as Facet>::SHAPE,
            AgentChatContextCommand::Remove(_) => <ChatContextDraft as Facet>::SHAPE,
        }
    }

    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&CloudTerrastodonExecutor>,
    ) -> Result<CliOutput> {
        match self.command {
            AgentChatContextCommand::Usage(a) => Ok(CliOutput::facet(
                rules
                    .chats()
                    .snapshot(a.chat_id)?
                    .usage_with_policy(None, &rules.load()?)?,
            )),
            AgentChatContextCommand::AutoMeter(a) => a.invoke(rules, origin),
            AgentChatContextCommand::Create(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatContextCommand::Edit(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatContextCommand::List(a) => a.invoke(rules),
            AgentChatContextCommand::Show(a) => a.invoke(rules),
            AgentChatContextCommand::Diff(a) => a.invoke(rules),
            AgentChatContextCommand::Commit(a) => a.invoke(rules, origin),
            AgentChatContextCommand::Import(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatContextCommand::Export(a) => a.invoke(rules),
            AgentChatContextCommand::Remove(a) => a.invoke(rules, origin),
        }
    }
}
