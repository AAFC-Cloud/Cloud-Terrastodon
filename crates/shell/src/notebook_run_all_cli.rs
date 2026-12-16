use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::notebook_host_client::request;
use crate::notebook_host_client::resolve_notebook;
use crate::notebook_host_client::wait_for_run;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Schedule every eligible code cell in saved order and return its run ID.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookRunAllArgs {
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Wait for the scheduled run to finish before returning.
    #[facet(figue::named, default)]
    pub wait: bool,
    /// Window process ID when more than one window is open.
    #[facet(figue::named)]
    pub pid: Option<u32>,
}

impl NotebookRunAllArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let notebook = resolve_notebook(self.notebook, executor)?;
        let reply = request(
            self.pid,
            NotebookHostRequest::RunAll {
                notebook,
                caller: Some(executor.caller().clone()),
            },
        )
        .await?;
        if !self.wait {
            return Ok(CliOutput::facet(reply));
        }
        let run = match &reply {
            NotebookHostReply::Started { run, .. } => Some(*run),
            _ => None,
        };
        let status = wait_for_run(self.pid, notebook, run, executor).await?;
        Ok(CliOutput::facet(NotebookHostReply::Status(status)))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookHostReply::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookRunAllArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookRunAllArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookRunAllArgs,
    ShellCommandContextRequirement::new::<NotebookRunAllArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
