use crate::NotebookCellDisclosure;
use crate::NotebookCellId;
use crate::NotebookCellKind;
use crate::NotebookCellName;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookSnapshot;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Append or insert a curated Code or Markdown cell into a Notebook.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellAddArgs {
    /// Cell source text (shell expression for `code`, Markdown prose for `markdown`).
    #[facet(figue::positional)]
    pub source: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Cell kind (`code` or `markdown`). Defaults to `code`.
    #[facet(figue::named, default)]
    pub kind: NotebookCellKind,
    /// Optional 0-based insertion index; appends to the end when omitted.
    #[facet(figue::named, default)]
    pub index: Option<usize>,
    /// Optional cell name for addressing alongside ordinals.
    #[facet(figue::named, default)]
    pub name: Option<NotebookCellName>,
}

impl NotebookCellAddArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let current = store.snapshot(id, None)?;
        let index = self
            .index
            .unwrap_or(current.cells.len())
            .min(current.cells.len());
        let disclosure = match executor.origin() {
            ExecutionOrigin::User => NotebookCellDisclosure::Private,
            ExecutionOrigin::Agent => NotebookCellDisclosure::SharedWithAgent,
        };
        store.append_event(
            id,
            executor.origin(),
            NotebookEventKind::CellInserted {
                cell_id: NotebookCellId::new(),
                index,
                kind: self.kind,
                name: self.name,
                source: self.source,
                disclosure,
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

cloud_terrastodon_registry::register_thing!(NotebookCellAddArgs);
cloud_terrastodon_registry::register_agent_command!(NotebookCellAddArgs, effects = [Write]);
crate::register_shell_command_context!(
    NotebookCellAddArgs,
    ShellCommandContextRequirement::new::<NotebookCellAddArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
