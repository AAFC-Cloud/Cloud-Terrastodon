use crate::AgentApprovalStore;
use crate::CloudTerrastodonShellExpression;
use crate::NotebookCellExecutionSummary;
use crate::NotebookCellKind;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellToolResults;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExpressionSurface;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;

/// Execute a curated Notebook code cell under the caller's own principal and
/// authorization policy, appending a lightweight execution summary event.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellRunArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
}

impl NotebookCellRunArgs {
    pub(crate) fn invoke<'a>(
        self,
        store: &'a NotebookStore,
        executor: &'a CloudTerrastodonExecutor,
        tool_results: Option<&'a ShellToolResults>,
        rule_store: &'a AgentApprovalStore,
        mut workspace: ShellVariableAccess<'a>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
            let snapshot = store.snapshot(id, None)?;
            let (_, cell) = snapshot.resolve_cell(&self.selector)?;
            ensure!(
                cell.kind == NotebookCellKind::Code,
                "cell {} is Markdown and cannot be executed",
                self.selector
            );
            let cell_id = cell.id;
            let source = cell.source.clone();
            let produces = cell.produces_variables.clone();
            let consumes = cell.consumes_variables.clone();

            let expression: CloudTerrastodonShellExpression = source.parse()?;
            let cell_executor = executor.with_scope_context(
                executor
                    .scope_context()
                    .clone()
                    .with_surface(ExpressionSurface::NotebookCell)
                    .with_notebook_id(id.to_string())
                    .with_cell_id(cell_id.to_string())
                    .with_new_cell_run(cloud_terrastodon_ctmp::digest(source.as_bytes())),
            );

            let run_result = async {
                let prepared = expression
                    .prepare_with_tool_results(
                        &cell_executor,
                        tool_results.unwrap_or(&ShellToolResults::default()),
                    )
                    .await?;
                prepared
                    .invoke_in(&cell_executor, rule_store, workspace.reborrow(), None, None)
                    .await
            }
            .await;

            match run_result {
                Ok(output) => {
                    let preview = output
                        .render(
                            Some(OutputFormat::Text),
                            false,
                            cell_executor.cancellation(),
                        )
                        .ok()
                        .flatten()
                        .map(|text| NotebookCellExecutionSummary::bounded_preview(&text));
                    let output_shape = output.peek_facet().map(|peek| peek.shape().to_string());
                    let summary = NotebookCellExecutionSummary {
                        executed_at: Timestamp::now(),
                        actor: cell_executor.origin(),
                        command: source,
                        succeeded: !output.is_failure(),
                        output_shape,
                        row_count: None,
                        preview,
                        error_summary: None,
                        assigned_variables: produces,
                        referenced_variables: consumes,
                    };
                    store.append_event(
                        id,
                        cell_executor.origin(),
                        NotebookEventKind::CellExecuted { cell_id, summary },
                    )?;
                    Ok(output)
                }
                Err(error) => {
                    let summary = NotebookCellExecutionSummary {
                        executed_at: Timestamp::now(),
                        actor: cell_executor.origin(),
                        command: source,
                        succeeded: false,
                        output_shape: None,
                        row_count: None,
                        preview: None,
                        error_summary: Some(NotebookCellExecutionSummary::bounded_preview(
                            &format!("{error:#}"),
                        )),
                        assigned_variables: produces,
                        referenced_variables: consumes,
                    };
                    let _ = store.append_event(
                        id,
                        cell_executor.origin(),
                        NotebookEventKind::CellExecuted { cell_id, summary },
                    );
                    Err(error)
                }
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellRunArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellRunArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellRunArgs,
    ShellCommandContextRequirement::new::<NotebookCellRunArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
