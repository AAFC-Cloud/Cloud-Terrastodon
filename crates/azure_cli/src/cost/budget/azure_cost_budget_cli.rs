use super::AzureCostBudgetListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect Azure Consumption budgets.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostBudgetArgs {
    #[facet(figue::subcommand)]
    pub command: AzureCostBudgetCommand,
}

impl AzureCostBudgetArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Read-only commands for Azure Consumption budgets.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureCostBudgetCommand {
    /// List Azure Consumption budgets for the selected scope.
    List(AzureCostBudgetListArgs),
}

impl AzureCostBudgetCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
