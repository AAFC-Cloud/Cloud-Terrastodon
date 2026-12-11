use crate::NotebookCellDisclosure;
use crate::NotebookCellShowView;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;

/// Inspect one Notebook cell by 0-based ordinal, cell name, or UUID at an optional revision.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellShowArgs {
    /// 0-based cell ordinal, optional cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Historical generational revision to inspect; defaults to the latest revision.
    #[facet(figue::named, default)]
    pub revision: Option<NotebookRevision>,
    /// Return only the cell's input source.
    #[facet(figue::named, default)]
    pub input: bool,
    /// Return the cell's execution output summary (requires explicit disclosure for Agents on Private cells).
    #[facet(figue::named, default)]
    pub output: bool,
}

impl NotebookCellShowArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let snapshot = store.snapshot(id, self.revision)?;
        let (ordinal, cell) = snapshot.resolve_cell(&self.selector)?;
        let wants_output = self.output || !self.input;
        let wants_input = self.input || !self.output;

        if wants_output
            && executor.origin() == ExecutionOrigin::Agent
            && cell.disclosure == NotebookCellDisclosure::Private
        {
            ensure!(
                false,
                "cell #{ordinal} ({}) is Private (human-only); toggle 'Shared with agent' on the cell before an agent may read its output",
                cell.id
            );
        }

        let view = NotebookCellShowView {
            notebook_id: snapshot.id,
            revision: snapshot.revision,
            ordinal,
            cell_id: cell.id,
            name: cell.name.clone(),
            kind: cell.kind,
            disclosure: cell.disclosure,
            input: wants_input.then(|| cell.source.clone()),
            output_summary: if wants_output {
                cell.last_execution.clone()
            } else {
                None
            },
            produces_variables: cell.produces_variables.clone(),
            consumes_variables: cell.consumes_variables.clone(),
        };
        Ok(CliOutput::facet(view))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookCellShowView::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellShowArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellShowArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookCellShowArgs,
    ShellCommandContextRequirement::new::<NotebookCellShowArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
