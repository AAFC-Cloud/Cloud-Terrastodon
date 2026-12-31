use cloud_terrastodon_azure::CostManagementTimeframeType;
use facet::Facet;

/// CLI timeframe selector for Azure Cost Management queries and forecasts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureCostTimeframeCli {
    #[default]
    BillingMonthToDate,
    MonthToDate,
    TheLastBillingMonth,
    TheLastMonth,
    WeekToDate,
    Custom,
}

impl From<AzureCostTimeframeCli> for CostManagementTimeframeType {
    fn from(value: AzureCostTimeframeCli) -> Self {
        match value {
            AzureCostTimeframeCli::BillingMonthToDate => Self::BillingMonthToDate,
            AzureCostTimeframeCli::MonthToDate => Self::MonthToDate,
            AzureCostTimeframeCli::TheLastBillingMonth => Self::TheLastBillingMonth,
            AzureCostTimeframeCli::TheLastMonth => Self::TheLastMonth,
            AzureCostTimeframeCli::WeekToDate => Self::WeekToDate,
            AzureCostTimeframeCli::Custom => Self::Custom,
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostTimeframeCli);
