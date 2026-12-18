use super::AgentChatForkCreateArgs;
use super::AgentChatForkRestoreArgs;
use super::AgentChatForkShowArgs;
use super::ChatFork;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::agent_chat::ChatStatus;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Fork a chat or restore an earlier context under the same chat ID.
#[derive(Debug, Facet)]
pub struct AgentChatForkArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatForkCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatForkCommand {
    /// Create an independent chat from a context window.
    Create(AgentChatForkCreateArgs),
    /// Publish an earlier context as a new revision of the same chat.
    Restore(AgentChatForkRestoreArgs),
    /// Show the parent backlink of a forked chat.
    Show(AgentChatForkShowArgs),
}

impl AgentChatForkArgs {
    pub(crate) fn reads_variable(&self, name: &str) -> bool {
        matches!(&self.command, AgentChatForkCommand::Create(args)
            if args.copy_variable.iter().any(|source| source.trim_start_matches('$').trim() == name))
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatForkCommand::Create(a) => AgentShellCommand::for_args(a),
            AgentChatForkCommand::Restore(a) => AgentShellCommand::for_args(a),
            AgentChatForkCommand::Show(a) => AgentShellCommand::for_args(a),
        }
    }

    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatForkCommand::Create(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatForkCommand::Restore(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatForkCommand::Show(_) => <Option<ChatFork> as Facet>::SHAPE,
        }
    }

    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        match self.command {
            AgentChatForkCommand::Create(a) => a.invoke(rules, origin, executor, variables).await,
            AgentChatForkCommand::Restore(a) => a.invoke(rules, origin),
            AgentChatForkCommand::Show(a) => a.invoke(rules),
        }
    }
}
