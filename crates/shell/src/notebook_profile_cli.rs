use crate::AgentApprovalStore;
use crate::CommandProfileId;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookStore;
use crate::NotebookSummary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Select the rule profile for future human and agent cells in this notebook.
#[derive(Debug, Clone, Facet)]
pub struct NotebookProfileArgs {
    #[facet(figue::positional)]
    pub notebook: NotebookId,
    /// A named profile or built-in:active to follow the workspace selection.
    #[facet(figue::named)]
    pub profile: CommandProfileId,
}

impl NotebookProfileArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        rules: &AgentApprovalStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Only a user can change the notebook profile"
        );
        rules.load()?.profile(&self.profile)?;
        let snapshot =
            executor
                .cancellation()
                .with_deferral("saving the notebook profile", |_| {
                    store.append_event(
                        self.notebook,
                        executor.origin(),
                        NotebookEventKind::RuleProfileSelected {
                            profile_id: self.profile,
                        },
                    )?;
                    store.snapshot(self.notebook, None)
                })?;
        Ok(CliOutput::facet(NotebookSummary::from(&snapshot)))
    }
}
cloud_terrastodon_registry::register_thing!(NotebookProfileArgs);
