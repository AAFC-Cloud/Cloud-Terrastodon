use super::AzureCostForecastArgs;
use super::AzureCostQueryArgs;
use super::account::AzureCostAccountArgs;
use super::alert::AzureCostAlertArgs;
use super::budget::AzureCostBudgetArgs;
use super::invoice::AzureCostInvoiceArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Analyze Azure Cost Management spend, forecasts, budgets, alerts, and billing invoices.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostArgs {
    #[facet(figue::subcommand)]
    pub command: AzureCostCommand,
}

impl AzureCostArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Subcommands for Azure Cost Management and Billing.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureCostCommand {
    /// Query actual or amortized Azure spend.
    Query(AzureCostQueryArgs),
    /// Forecast future Azure spend.
    Forecast(AzureCostForecastArgs),
    /// Inspect Azure Consumption budgets.
    #[facet(figue::alias = "budgets")]
    Budget(AzureCostBudgetArgs),
    /// Inspect Azure Cost Management alerts.
    #[facet(figue::alias = "alerts")]
    Alert(AzureCostAlertArgs),
    /// Inspect Azure Billing accounts.
    #[facet(figue::alias = "accounts")]
    Account(AzureCostAccountArgs),
    /// Inspect Azure Billing invoices.
    #[facet(figue::alias = "invoices")]
    Invoice(AzureCostInvoiceArgs),
}

impl AzureCostCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::Query(args) => Box::pin(args.invoke(executor)).await,
            Self::Forecast(args) => Box::pin(args.invoke(executor)).await,
            Self::Budget(args) => Box::pin(args.invoke(executor)).await,
            Self::Alert(args) => Box::pin(args.invoke(executor)).await,
            Self::Account(args) => Box::pin(args.invoke(executor)).await,
            Self::Invoice(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
