use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookSnapshot;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Remove a cell from a Notebook's latest revision (history stays intact in the append-only log).
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellRemoveArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
}

impl NotebookCellRemoveArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let current = store.snapshot(id, None)?;
        let (_, cell) = current.resolve_cell(&self.selector)?;
        let cell_id = cell.id;
        store.append_event(
            id,
            executor.origin(),
            NotebookEventKind::CellRemoved { cell_id },
        )?;
        if let Some(variables) = variables {
            variables.notebook_outputs.clear_cell(id, cell_id);
        }
        let mut updated = store.snapshot(id, None)?;
        NotebookShowArgs::redact_for_origin(&mut updated, executor.origin());
        Ok(CliOutput::facet(updated))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookSnapshot::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellRemoveArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellRemoveArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellRemoveArgs,
    ShellCommandContextRequirement::new::<NotebookCellRemoveArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
