use super::AzureBillingAccountListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect Azure Billing accounts.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostAccountArgs {
    #[facet(figue::subcommand)]
    pub command: AzureCostAccountCommand,
}

impl AzureCostAccountArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Read-only commands for Azure Billing accounts.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureCostAccountCommand {
    /// List Azure Billing accounts visible to the authenticated identity.
    List(AzureBillingAccountListArgs),
}

impl AzureCostAccountCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
