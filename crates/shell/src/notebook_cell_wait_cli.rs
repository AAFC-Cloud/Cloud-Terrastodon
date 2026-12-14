use crate::NotebookHostReply;
use crate::NotebookId;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::notebook_host_client::resolve_notebook;
use crate::notebook_host_client::wait_for_cell;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Wait for a specific cell run to reach a terminal state.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellWaitArgs {
    /// Wait for this specific retained run.
    #[facet(figue::named, default)]
    pub run: Option<crate::NotebookRunId>,
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookCellWaitArgs {
    pub(crate) async fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let status = wait_for_cell(
            self.pid,
            notebook,
            &self.selector,
            self.run,
            store,
            executor,
        )
        .await?;
        Ok(CliOutput::facet(NotebookHostReply::Status(status)))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellWaitArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellWaitArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookCellWaitArgs,
    ShellCommandContextRequirement::new::<NotebookCellWaitArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
