use crate::NotebookCellName;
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

/// Replace the source (and optional name) of an existing Notebook cell.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellUpdateArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Updated cell source text.
    #[facet(figue::positional)]
    pub source: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Optional replacement cell name.
    #[facet(figue::named, default)]
    pub name: Option<NotebookCellName>,
}

impl NotebookCellUpdateArgs {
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
        let updated_source = cell.source != self.source;
        store.append_event(
            id,
            executor.origin(),
            NotebookEventKind::CellUpdated {
                cell_id,
                source: self.source,
                name: self.name,
            },
        )?;
        if let Some(variables) = variables
            && updated_source
        {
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

cloud_terrastodon_registry::register_thing!(NotebookCellUpdateArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellUpdateArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellUpdateArgs,
    ShellCommandContextRequirement::new::<NotebookCellUpdateArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
