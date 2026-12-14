use crate::NotebookStore;
use crate::NotebookSummary;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Create a new persisted Notebook with an explicit title.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCreateArgs {
    /// Notebook title shown in listings and snapshots.
    #[facet(figue::positional)]
    pub title: String,
}

impl NotebookCreateArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let snapshot = store.create(self.title, executor.origin())?;
        Ok(CliOutput::facet(NotebookSummary::from(&snapshot)))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookSummary::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCreateArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCreateArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCreateArgs,
    ShellCommandContextRequirement::new::<NotebookCreateArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
