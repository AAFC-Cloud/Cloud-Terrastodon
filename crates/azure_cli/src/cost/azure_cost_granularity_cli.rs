use cloud_terrastodon_azure::CostManagementQueryDatasetGranularityType;
use facet::Facet;

/// CLI row granularity selector for Azure Cost Management queries and forecasts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureCostGranularityCli {
    #[default]
    Daily,
    Monthly,
    None,
}

impl From<AzureCostGranularityCli> for CostManagementQueryDatasetGranularityType {
    fn from(value: AzureCostGranularityCli) -> Self {
        match value {
            AzureCostGranularityCli::Daily => Self::Daily,
            AzureCostGranularityCli::Monthly => Self::Monthly,
            AzureCostGranularityCli::None => Self::None,
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostGranularityCli);
