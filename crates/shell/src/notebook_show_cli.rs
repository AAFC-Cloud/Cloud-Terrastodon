use crate::NotebookCellDisclosure;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookSnapshot;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Shape;

/// Show a Notebook snapshot at the latest or a historical revision.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookShowArgs {
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Historical generational revision to inspect; defaults to the latest revision.
    #[facet(figue::named, default)]
    pub revision: Option<NotebookRevision>,
}

impl NotebookShowArgs {
    pub(crate) fn resolve_notebook_id(
        explicit: Option<NotebookId>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<NotebookId> {
        if let Some(id) = explicit {
            return Ok(id);
        }
        let ambient = executor
            .scope_context()
            .effective_notebook_id()
            .ok_or_else(|| eyre!("no active notebook in scope; pass --notebook <ID> explicitly"))?;
        ambient.parse()
    }

    pub(crate) fn redact_for_origin(snapshot: &mut NotebookSnapshot, origin: ExecutionOrigin) {
        if origin == ExecutionOrigin::Agent {
            snapshot.saved_variables.clear();
            for cell in &mut snapshot.cells {
                cell.save_results = false;
                if cell.disclosure == NotebookCellDisclosure::Private {
                    cell.update_source(String::new());
                    cell.last_execution = None;
                }
            }
        }
    }

    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let id = Self::resolve_notebook_id(self.notebook, executor)?;
        let mut snapshot = store.snapshot(id, self.revision)?;
        Self::redact_for_origin(&mut snapshot, executor.origin());
        Ok(CliOutput::facet(snapshot))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookSnapshot::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookShowArgs);
cloud_terrastodon_registry::register_agent_command!(NotebookShowArgs, effects = [Read]);
crate::register_shell_command_context!(
    NotebookShowArgs,
    ShellCommandContextRequirement::new::<NotebookShowArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
