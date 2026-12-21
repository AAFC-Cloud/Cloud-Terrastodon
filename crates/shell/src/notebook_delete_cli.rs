use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Permanently delete the selected notebook and its entire revision history.
#[derive(Debug, Clone, Facet)]
pub struct NotebookDeleteArgs {
    #[facet(figue::positional)]
    pub notebook: NotebookId,
    /// Latest revision reviewed in the notebook list. Later edits prevent deletion.
    #[facet(figue::named)]
    pub revision: NotebookRevision,
    /// Confirm that the notebook and its history cannot be recovered.
    #[facet(figue::named, default)]
    pub confirm: bool,
}

impl NotebookDeleteArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        ensure!(
            self.confirm,
            "Review the notebook and use --confirm to delete it permanently"
        );
        scope.with_deferral("deleting the notebook", |_| {
            store.delete(self.notebook, self.revision)
        })?;
        Ok(CliOutput::facet(self.notebook))
    }
}

cloud_terrastodon_registry::register_thing!(NotebookDeleteArgs);
cloud_terrastodon_registry::register_agent_command!(NotebookDeleteArgs, effects = [Write]);
crate::register_shell_command_context!(
    NotebookDeleteArgs,
    ShellCommandContextRequirement::new::<NotebookDeleteArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
