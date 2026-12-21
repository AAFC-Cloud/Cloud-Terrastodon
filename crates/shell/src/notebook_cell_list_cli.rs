use crate::CloudTerrastodonShellExpression;
use crate::NotebookCellKind;
use crate::NotebookCellState;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List all cells of a Notebook at the latest or a specified generational revision.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellListArgs {
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Historical generational revision to inspect; defaults to the latest revision.
    #[facet(figue::named, default)]
    pub revision: Option<NotebookRevision>,
}

impl NotebookCellListArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let mut snapshot = store.snapshot(id, self.revision)?;
        NotebookShowArgs::redact_for_origin(&mut snapshot, executor.origin());
        for cell in &mut snapshot.cells {
            executor.cancellation().bail_if_cancelled()?;
            if cell.kind == NotebookCellKind::Code {
                cell.output_type = cell
                    .source
                    .parse::<CloudTerrastodonShellExpression>()
                    .ok()
                    .and_then(|expr| expr.notebook_output_type(variables))
                    .or_else(|| {
                        cell.last_execution
                            .as_ref()
                            .filter(|run| run.command == cell.source && run.succeeded)?
                            .output_shape
                            .clone()
                    });
            }
        }
        Ok(CliOutput::facet(snapshot.cells))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<NotebookCellState>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellListArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellListArgs,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    NotebookCellListArgs,
    ShellCommandContextRequirement::new::<NotebookCellListArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
