use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookSnapshot;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Move a cell to a new 0-based position within the Notebook's latest revision.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellMoveArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target 0-based index; values past the last cell move it to the end.
    #[facet(figue::positional)]
    pub to_index: usize,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
}

impl NotebookCellMoveArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let current = store.snapshot(id, None)?;
        let (_, cell) = current.resolve_cell(&self.selector)?;
        let cell_id = cell.id;
        store.append_event(
            id,
            executor.origin(),
            NotebookEventKind::CellMoved {
                cell_id,
                to_index: self.to_index,
            },
        )?;
        let mut updated = store.snapshot(id, None)?;
        NotebookShowArgs::redact_for_origin(&mut updated, executor.origin());
        Ok(CliOutput::facet(updated))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookSnapshot::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellMoveArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellMoveArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellMoveArgs,
    ShellCommandContextRequirement::new::<NotebookCellMoveArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
