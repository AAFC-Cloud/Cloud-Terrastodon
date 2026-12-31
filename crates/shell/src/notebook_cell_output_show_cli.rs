use crate::NotebookCellId;
use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use crate::notebook_host_client::request;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Read a completed result in this session or a shared result from an open window.
/// Pipe it to `try` to use the value or `match Err` to inspect a diagnostic.
#[derive(Debug, Clone, Facet)]
pub struct NotebookCellOutputShowArgs {
    /// Stable UUID printed in the cell footer.
    #[facet(figue::positional)]
    pub cell: NotebookCellId,
    /// Target notebook, defaulting to the current notebook.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
    /// Read the shared cell from a specific window when more than one is open.
    #[facet(figue::named, default)]
    pub pid: Option<u32>,
}

impl NotebookCellOutputShowArgs {
    /// Copyable shell syntax. Both identifiers are validated UUIDs.
    pub fn command(&self) -> String {
        let mut command = format!("notebook cell output show {}", self.cell);
        if let Some(id) = self.notebook {
            command.push_str(&format!(" --notebook {id}"));
        }
        if let Some(pid) = self.pid {
            command.push_str(&format!(" --pid {pid}"));
        }
        command
    }

    pub(crate) async fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
        let agent = executor.origin() == ExecutionOrigin::Agent;
        let snapshot = agent.then(|| store.snapshot(id, None)).transpose()?;
        let expected_source = if let Some(snapshot) = &snapshot {
            let cell = snapshot
                .cells
                .iter()
                .find(|cell| cell.id == self.cell)
                .ok_or_else(|| eyre!("No such cell in notebook {id}"))?;
            ensure!(
                cell.disclosure.allows_agent_read()
                    && variables
                        .is_none_or(|vars| vars.notebook_outputs.allows_agent_read(id, self.cell)),
                "Cell {} is Private (human-only)",
                self.cell
            );
            Some(cell.source.as_str())
        } else {
            None
        };
        if self.pid.is_none() {
            if let Some(outcome) = variables.and_then(|vars| {
                vars.notebook_outputs
                    .get(id, self.cell, None, expected_source)
            }) {
                ensure!(
                    !agent || !outcome.provenance().has_hidden_content(),
                    "Cell output is hidden"
                );
                return outcome.view(executor.cancellation());
            }
            if !agent && variables.is_some_and(|vars| vars.standalone) {
                let snapshot = store.snapshot(id, None)?;
                if let Some(cell) = snapshot
                    .cells
                    .iter()
                    .find(|cell| cell.id == self.cell && cell.save_results)
                    && let Some(result) = store.restore_values(&snapshot)?.notebook_outputs.get(
                        id,
                        self.cell,
                        None,
                        Some(&cell.source),
                    )
                {
                    return result.view(executor.cancellation());
                }
            }
            // A missing result inside its own notebook must never resolve to
            // an older copy in another window.
            ensure!(
                executor
                    .scope_context()
                    .notebook_id
                    .as_deref()
                    .is_none_or(|current| current != id.to_string()),
                "No result for cell {} in this session. Run it in notebook {id} first.",
                self.cell
            );
        }
        let reply = request(
            self.pid,
            NotebookHostRequest::CellOutput {
                notebook: id,
                cell: self.cell,
            },
        )
        .await
        .wrap_err_with(|| {
            format!(
                "Reading shared result for cell {} from an open notebook window",
                self.cell
            )
        })?;
        let NotebookHostReply::CellOutput { status, output } = reply else {
            bail!("The notebook window returned no cell result");
        };
        ensure!(
            status.notebook_id == id && output.cell == self.cell,
            "Notebook window returned a different cell"
        );
        ensure!(
            !output.provenance.has_hidden_content(),
            "Cell output is hidden"
        );
        Ok(output.into_output())
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellOutputShowArgs);
cloud_terrastodon_registry::register_agent_command!(NotebookCellOutputShowArgs, effects = [Read]);
crate::register_shell_command_context!(
    NotebookCellOutputShowArgs,
    ShellCommandContextRequirement::new::<NotebookCellOutputShowArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
