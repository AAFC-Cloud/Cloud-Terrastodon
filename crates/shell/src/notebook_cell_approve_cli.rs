use crate::NotebookCellId;
use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::NotebookRunId;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Approve just the current cell invocation after checking its scheduled source and run ID.
#[derive(Debug, Clone, Facet)]
pub struct NotebookCellApproveArgs {
    /// ID of the cell awaiting approval.
    #[facet(figue::positional)]
    pub cell: NotebookCellId,
    /// Exact reviewed expression from notebook status.
    #[facet(figue::named)]
    pub source: String,
    /// Target notebook.
    #[facet(figue::named)]
    pub notebook: NotebookId,
    /// Scheduled run holding the pending approval.
    #[facet(figue::named)]
    pub run: NotebookRunId,
    /// Window to contact.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
impl NotebookCellApproveArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User
                && executor.scope_context().notebook_id.is_none(),
            "Resolve approvals from a user CLI session"
        );
        let reply = crate::notebook_host_client::request(
            self.pid,
            NotebookHostRequest::CellApprove {
                notebook: self.notebook,
                run: self.run,
                cell: self.cell,
                source: self.source,
            },
        )
        .await?;
        Ok(CliOutput::facet(reply))
    }
    pub(crate) fn static_source_shape(&self) -> &'static facet::Shape {
        NotebookHostReply::SHAPE
    }
}
cloud_terrastodon_registry::register_thing!(NotebookCellApproveArgs);
cloud_terrastodon_registry::register_agent_command!(NotebookCellApproveArgs, effects = [Write]);
