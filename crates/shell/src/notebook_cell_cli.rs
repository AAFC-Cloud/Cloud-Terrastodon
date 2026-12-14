use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::NotebookCellAddArgs;
use crate::NotebookCellCancelArgs;
use crate::NotebookCellListArgs;
use crate::NotebookCellMoveArgs;
use crate::NotebookCellRemoveArgs;
use crate::NotebookCellRunArgs;
use crate::NotebookCellShowArgs;
use crate::NotebookCellStartArgs;
use crate::NotebookCellUpdateArgs;
use crate::NotebookCellWaitArgs;
use crate::NotebookStore;
use crate::ShellToolResults;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;

/// Inspect, curate, and run cells inside an event-sourced Notebook.
#[derive(Debug, Clone, Facet)]
pub struct NotebookCellArgs {
    #[facet(figue::subcommand)]
    pub command: NotebookCellCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum NotebookCellCommand {
    /// List cells in a Notebook at the latest or a historical revision.
    List(NotebookCellListArgs),
    /// Show a single cell by 0-based ordinal, cell name, or UUID.
    Show(NotebookCellShowArgs),
    /// Add or insert a curated Code or Markdown cell.
    Add(NotebookCellAddArgs),
    /// Update an existing cell's source or name.
    Update(NotebookCellUpdateArgs),
    /// Remove a cell from the latest revision.
    Remove(NotebookCellRemoveArgs),
    /// Move a cell to a new position in the latest revision.
    Move(NotebookCellMoveArgs),
    /// Execute a code cell under the caller's own principal and permissions.
    Run(NotebookCellRunArgs),
    /// Schedule one cell in the live host run without waiting.
    Start(NotebookCellStartArgs),
    /// Wait for a scheduled cell run to finish.
    Wait(NotebookCellWaitArgs),
    /// Approve one pending notebook play from the user CLI.
    Approve(crate::notebook_cell_approve_cli::NotebookCellApproveArgs),
    /// Cancel one cell inside the active host run.
    Cancel(NotebookCellCancelArgs),
}

impl NotebookCellArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            NotebookCellCommand::List(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Show(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Add(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Update(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Remove(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Move(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Run(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Start(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Wait(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Cancel(args) => AgentShellCommand::for_args(args),
            NotebookCellCommand::Approve(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            NotebookCellCommand::List(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Show(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Add(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Update(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Remove(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Move(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Run(_) => None,
            NotebookCellCommand::Start(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Wait(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Cancel(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCellCommand::Approve(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
        }
    }

    pub(crate) fn invoke<'a>(
        self,
        store: &'a NotebookStore,
        executor: &'a CloudTerrastodonExecutor,
        tool_results: Option<&'a ShellToolResults>,
        rule_store: &'a AgentApprovalStore,
        workspace: ShellVariableAccess<'a>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            match self.command {
                NotebookCellCommand::List(args) => args.invoke(store, executor),
                NotebookCellCommand::Show(args) => args.invoke(store, executor),
                NotebookCellCommand::Add(args) => args.invoke(store, executor),
                NotebookCellCommand::Update(args) => args.invoke(store, executor),
                NotebookCellCommand::Remove(args) => args.invoke(store, executor),
                NotebookCellCommand::Move(args) => args.invoke(store, executor),
                NotebookCellCommand::Run(args) => {
                    args.invoke(store, executor, tool_results, rule_store, workspace)
                        .await
                }
                NotebookCellCommand::Start(args) => args.invoke(executor).await,
                NotebookCellCommand::Wait(args) => args.invoke(store, executor).await,
                NotebookCellCommand::Cancel(args) => args.invoke(executor).await,
                NotebookCellCommand::Approve(args) => args.invoke(executor).await,
            }
        })
    }
}
