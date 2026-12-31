use super::AzureBillingInvoiceListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect Azure Billing invoices.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostInvoiceArgs {
    #[facet(figue::subcommand)]
    pub command: AzureCostInvoiceCommand,
}

impl AzureCostInvoiceArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Read-only commands for Azure Billing invoices.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureCostInvoiceCommand {
    /// List Azure Billing invoices for a billing account or subscription.
    List(AzureBillingInvoiceListArgs),
}

impl AzureCostInvoiceCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
