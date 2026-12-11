use crate::NotebookStore;
use crate::NotebookSummary;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// List all persisted Notebooks in the current configuration scope.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookListArgs {}

impl NotebookListArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        _scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let summaries = store.list()?;
        Ok(CliOutput::facet(summaries))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<NotebookSummary>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookListArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookListArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookListArgs,
    ShellCommandContextRequirement::new::<NotebookListArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
