use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use cloud_terrastodon_azure::AzureCostRow;

/// Bottom breakdown card dimensions shown beneath the Cost Analysis primary chart.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum CostBreakdownDimension {
    ServiceName,
    Location,
    ResourceGroup,
}

impl CostBreakdownDimension {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::ServiceName => "Service name",
            Self::Location => "Location",
            Self::ResourceGroup => "Resource group",
        }
    }

    #[must_use]
    pub fn extract(self, row: &AzureCostRow) -> Option<String> {
        match self {
            Self::ServiceName => non_empty(row.service_name.as_deref()),
            Self::Location => non_empty(row.location.as_deref()),
            Self::ResourceGroup => non_empty(row.resource_group.as_deref()).or_else(|| {
                row.resource_id
                    .as_deref()
                    .and_then(|id| parse_arm_resource_metadata(id).2)
            }),
        }
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
