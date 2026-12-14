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

/// Start or attach to the live Notebook host session in a running window.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookStartArgs {
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookStartArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let reply = request(self.pid, NotebookHostRequest::Start { notebook }).await?;
        Ok(CliOutput::facet(reply))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookStartArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookStartArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookStartArgs,
    ShellCommandContextRequirement::new::<NotebookStartArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
