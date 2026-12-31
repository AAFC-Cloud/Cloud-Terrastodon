use crate::NotebookCellId;
use crate::NotebookDataChange;
use crate::NotebookDataCursor;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookStore;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Inspect local snapshots or change what a notebook saves on future runs.
#[derive(Debug, Clone, Facet)]
pub struct NotebookPersistenceArgs {
    #[facet(figue::positional)]
    pub notebook: NotebookId,
    /// Target one cell by UUID.
    #[facet(figue::named, default)]
    pub cell: Option<NotebookCellId>,
    /// Target one named binding.
    #[facet(figue::named, default)]
    pub variable: Option<String>,
    /// Save future results or assignments for the target.
    #[facet(figue::named, default)]
    pub save: bool,
    /// Disable persistence for the target.
    #[facet(figue::named, default)]
    pub forget: bool,
    /// Clear local values, keeping preferences. Omit the target to clear all.
    #[facet(figue::named, default)]
    pub clear: bool,
}
impl NotebookPersistenceArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Only users can manage saved notebook data"
        );
        ensure!(
            self.cell.is_none() || self.variable.is_none(),
            "Choose one target"
        );
        ensure!(
            [self.save, self.forget, self.clear]
                .into_iter()
                .filter(|v| *v)
                .count()
                <= 1,
            "Choose one persistence action"
        );
        let variable = self
            .variable
            .as_deref()
            .map(ShellVariables::validate_name)
            .transpose()?
            .map(str::to_owned);
        let id = self.notebook;
        let snapshot = store.snapshot(id, None)?;
        if let Some(cell) = self.cell {
            ensure!(
                snapshot.cells.iter().any(|c| c.id == cell),
                "Unknown notebook cell"
            );
        }
        executor
            .cancellation()
            .with_deferral("Saving notebook preferences", |_| {
                if self.save || self.forget {
                    let event = if let Some(cell) = self.cell {
                        NotebookEventKind::SaveResults {
                            cells: vec![cell],
                            enabled: self.save,
                        }
                    } else {
                        NotebookEventKind::SaveVariable {
                            name: variable
                                .ok_or_else(|| eyre::eyre!("Specify --cell or --variable"))?,
                            enabled: self.save,
                        }
                    };
                    store.append_event(id, ExecutionOrigin::User, event)?;
                } else if self.clear {
                    let change = if let Some(cell) = self.cell {
                        NotebookDataChange::ClearCell(cell)
                    } else if let Some(name) = variable {
                        NotebookDataChange::ClearVariable(name)
                    } else {
                        NotebookDataChange::Clear
                    };
                    let mut cursor = NotebookDataCursor::new(store.data_status(id)?);
                    store.save_changes(id, &[change], &mut cursor)?;
                }
                let snapshot = store.snapshot(id, None)?;
                let values = store.restore_values(&snapshot)?;
                let mut rows = Vec::new();
                for cell in snapshot.cells.iter().filter(|cell| cell.save_results) {
                    rows.push(format!(
                        "Cell {} · {}",
                        cell.id,
                        if values.restored.contains_key(&cell.id) {
                            "saved"
                        } else {
                            "no local value"
                        }
                    ));
                }
                for name in snapshot.saved_variables {
                    rows.push(format!(
                        "Variable {name} · {}",
                        if values.get(&name).is_some() {
                            "saved"
                        } else {
                            "no local value"
                        }
                    ));
                }
                for (name, id) in values.writers {
                    rows.push(format!("Variable {name} · saved by {id}"));
                }
                rows.extend(values.restore_errors);
                Ok(CliOutput::facet(rows))
            })
    }
}
cloud_terrastodon_registry::register_thing!(NotebookPersistenceArgs);
