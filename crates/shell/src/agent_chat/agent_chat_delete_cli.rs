use super::ChatStore;
use crate::AgentChatThreadId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Permanently delete the selected chat and its entire revision history.
#[derive(Debug, Clone, Facet)]
pub struct AgentChatDeleteArgs {
    #[facet(figue::positional)]
    pub chat_id: AgentChatThreadId,
    /// Latest revision reviewed in the chat list. Later edits prevent deletion.
    #[facet(figue::named)]
    pub revision: u64,
    /// Confirm that the chat and its history cannot be recovered.
    #[facet(figue::named, default)]
    pub confirm: bool,
}

impl AgentChatDeleteArgs {
    pub(crate) fn invoke(self, store: &ChatStore, scope: &CancellationScope) -> Result<CliOutput> {
        ensure!(
            self.confirm,
            "Review the chat and use --confirm to delete it permanently"
        );
        scope.with_deferral("deleting the chat", |_| {
            store.delete(self.chat_id, self.revision)
        })?;
        Ok(CliOutput::facet(self.chat_id))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDeleteArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDeleteArgs, effects = [Write]);
crate::register_shell_command_context!(
    AgentChatDeleteArgs,
    ShellCommandContextRequirement::new::<AgentChatDeleteArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
