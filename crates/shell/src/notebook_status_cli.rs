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

/// Show the host session state, active run, and per-cell progress.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookStatusArgs {
    /// Inspect a specific run retained by the host.
    #[facet(figue::named, default)]
    pub run: Option<crate::NotebookRunId>,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookStatusArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let reply = request(
            self.pid,
            NotebookHostRequest::Status {
                notebook,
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

cloud_terrastodon_registry::register_thing!(NotebookStatusArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookStatusArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookStatusArgs,
    ShellCommandContextRequirement::new::<NotebookStatusArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
