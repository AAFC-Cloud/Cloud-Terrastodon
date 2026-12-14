use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::NotebookRunId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::notebook_host_client::request;
use crate::notebook_host_client::resolve_notebook;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Cancel one cell inside the active Notebook run.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellCancelArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Only cancel if this is still the active run.
    #[facet(figue::named, default)]
    pub run: Option<NotebookRunId>,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookCellCancelArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let reply = request(
            self.pid,
            NotebookHostRequest::CellCancel {
                notebook,
                selector: self.selector,
                run: self.run,
            },
        )
        .await?;
        Ok(CliOutput::facet(reply))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellCancelArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellCancelArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellCancelArgs,
    ShellCommandContextRequirement::new::<NotebookCellCancelArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
