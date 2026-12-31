use super::AzureCostAlertListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect Azure Cost Management alerts.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostAlertArgs {
    #[facet(figue::subcommand)]
    pub command: AzureCostAlertCommand,
}

impl AzureCostAlertArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Read-only commands for Azure Cost Management alerts.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureCostAlertCommand {
    /// List Azure Cost Management alerts for the selected scope.
    List(AzureCostAlertListArgs),
}

impl AzureCostAlertCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
