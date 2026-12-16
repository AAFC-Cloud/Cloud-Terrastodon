use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::notebook_host_client::request;
use crate::notebook_host_client::resolve_notebook;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Schedule one Notebook cell and return its run ID immediately.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellStartArgs {
    /// Wait for this run to reach idle and return its terminal outcome.
    #[facet(figue::named, default)]
    pub wait: bool,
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

impl NotebookCellStartArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let reply = request(
            self.pid,
            NotebookHostRequest::CellStart {
                caller: Some(executor.caller().clone()),
                notebook,
                selector: self.selector,
            },
        )
        .await?;
        if self.wait
            && let NotebookHostReply::Started { run, .. } = &reply
        {
            let status =
                crate::notebook_host_client::wait_for_run(self.pid, notebook, Some(*run), executor)
                    .await?;
            return Ok(CliOutput::facet(NotebookHostReply::Status(status)));
        }
        Ok(CliOutput::facet(reply))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellStartArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellStartArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellStartArgs,
    ShellCommandContextRequirement::new::<NotebookCellStartArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
