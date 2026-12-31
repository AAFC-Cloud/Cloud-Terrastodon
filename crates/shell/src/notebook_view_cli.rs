use crate::NotebookId;
use crate::NotebookInspection;
use crate::NotebookStore;
use crate::NotebookSummary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Inspect saved variable names, revision history or permission profiles without executing cells.
#[derive(Clone, Debug, Facet)]
pub struct NotebookViewArgs {
    /// Persisted notebook ID.
    #[facet(figue::named)]
    pub notebook: NotebookId,
    /// Section to inspect.
    #[facet(figue::named)]
    pub view: NotebookInspection,
}

impl NotebookViewArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Only users can inspect saved notebook views"
        );
        let snapshot = store.snapshot(self.notebook, None)?;
        Ok(match self.view {
            NotebookInspection::Permissions => CliOutput::facet(NotebookSummary::from(&snapshot)),
            NotebookInspection::Variables => CliOutput::facet(
                store
                    .data_status(self.notebook)?
                    .variables
                    .into_iter()
                    .collect::<Vec<_>>(),
            ),
            NotebookInspection::History => CliOutput::facet(
                store
                    .load_events(self.notebook)?
                    .into_iter()
                    .map(|event| event.revision)
                    .collect::<Vec<_>>(),
            ),
        })
    }
}
cloud_terrastodon_registry::register_thing!(NotebookViewArgs);
