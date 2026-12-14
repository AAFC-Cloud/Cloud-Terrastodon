use crate::NotebookHostReply;
use crate::NotebookId;
use crate::NotebookRunId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::notebook_host_client::resolve_notebook;
use crate::notebook_host_client::wait_for_run;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Wait until the Notebook host is idle or a specific run finishes.
///
/// A paused session is not idle, so waiting continues until the run is
/// resumed, cancelled, or completes.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookWaitArgs {
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Specific run to wait for; defaults to waiting for idle.
    #[facet(figue::named, default)]
    pub run: Option<NotebookRunId>,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookWaitArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let status = wait_for_run(self.pid, notebook, self.run, executor).await?;
        Ok(CliOutput::facet(NotebookHostReply::Status(status)))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookWaitArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookWaitArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookWaitArgs,
    ShellCommandContextRequirement::new::<NotebookWaitArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
