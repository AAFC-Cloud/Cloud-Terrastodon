use cloud_terrastodon_azure::CostManagementExportType;
use facet::Facet;

/// CLI cost metric selector (`actual-cost`, `amortized-cost`, or `usage`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureCostTypeCli {
    #[default]
    ActualCost,
    AmortizedCost,
    Usage,
}

impl From<AzureCostTypeCli> for CostManagementExportType {
    fn from(value: AzureCostTypeCli) -> Self {
        match value {
            AzureCostTypeCli::ActualCost => Self::ActualCost,
            AzureCostTypeCli::AmortizedCost => Self::AmortizedCost,
            AzureCostTypeCli::Usage => Self::Usage,
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostTypeCli);
