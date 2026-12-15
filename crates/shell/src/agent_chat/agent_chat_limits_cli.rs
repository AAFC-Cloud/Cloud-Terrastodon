use super::*;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatLimitsArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatLimitsCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatLimitsCommand {
    /// Inspect the context and output token limits.
    Show(AgentChatLimitsShowArgs),
    /// Stream context usage, optionally filtering for threshold crossings.
    Watch(AgentChatLimitsWatchArgs),
    /// Set context or output sharing token limits.
    Set(AgentChatLimitsSetArgs),
}
impl AgentChatLimitsArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatLimitsCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentChatLimitsCommand::Watch(a) => AgentShellCommand::for_args(a),
            AgentChatLimitsCommand::Set(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatLimitsCommand::Show(_a) => <ChatUsage as Facet>::SHAPE,
            AgentChatLimitsCommand::Watch(_) => <Vec<ChatUsage> as Facet>::SHAPE,
            AgentChatLimitsCommand::Set(_a) => <ChatLimits as Facet>::SHAPE,
        }
    }
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        match self.command {
            AgentChatLimitsCommand::Watch(a) => {
                a.invoke(
                    rules,
                    executor.ok_or_else(|| eyre::eyre!("Executor required"))?,
                )
                .await
            }
            AgentChatLimitsCommand::Show(a) => Ok(CliOutput::facet(
                store
                    .snapshot(a.chat_id)?
                    .usage_with_policy(a.draft, &rules.load()?)?,
            )),
            AgentChatLimitsCommand::Set(a) => Ok(CliOutput::facet({
                let chat = store.snapshot(a.chat_id)?;
                let mut limits = chat.limits;
                eyre::ensure!(
                    [a.inherit, a.max, a.context_tokens.is_some()]
                        .into_iter()
                        .filter(|v| *v)
                        .count()
                        <= 1,
                    "Choose --inherit, --max or --context-tokens"
                );
                limits.context_tokens =
                    if a.inherit {
                        None
                    } else if a.max {
                        Some(chat.measurement.model_maximum.ok_or_else(|| {
                            eyre::eyre!("Model maximum has not been measured yet")
                        })?)
                    } else {
                        a.context_tokens.or(limits.context_tokens)
                    };
                eyre::ensure!(
                    !a.inherit_share || a.share_tokens.is_none(),
                    "Choose --inherit-share or --share-tokens"
                );
                if a.inherit_share {
                    limits.share_tokens = ChatLimits::default().share_tokens;
                } else if let Some(n) = a.share_tokens {
                    limits.share_tokens = Some(n);
                }
                store
                    .append(
                        a.chat_id,
                        Some(chat.status.revision),
                        origin,
                        ChatChange::Limits(limits),
                    )?
                    .limits
            })),
        }
    }
}
