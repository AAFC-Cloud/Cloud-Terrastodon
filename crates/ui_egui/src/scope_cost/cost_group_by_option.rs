use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use crate::scope_cost::cost_grouping_bucket::CostGroupingBucket;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::CostManagementGroupBy;

/// User-selectable `Group by` dimension in the Cost Analysis controls bar.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) enum CostGroupByOption {
    #[default]
    None,
    Resource,
    ResourceGroup,
    ServiceName,
    Location,
    Meter,
    ResourceType,
    ServiceTier,
}

impl CostGroupByOption {
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::Resource,
        Self::ResourceGroup,
        Self::ServiceName,
        Self::Location,
        Self::Meter,
        Self::ResourceType,
        Self::ServiceTier,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Resource => "Resource",
            Self::ResourceGroup => "Resource group",
            Self::ServiceName => "Service name",
            Self::Location => "Location",
            Self::Meter => "Meter",
            Self::ResourceType => "Resource type",
            Self::ServiceTier => "Service tier",
        }
    }

    #[must_use]
    pub const fn to_api_group_by(self) -> CostManagementGroupBy {
        match self {
            Self::None => CostManagementGroupBy::None,
            Self::Resource => CostManagementGroupBy::Resource,
            Self::ResourceGroup => CostManagementGroupBy::ResourceGroup,
            Self::ServiceName => CostManagementGroupBy::ServiceName,
            Self::Location => CostManagementGroupBy::Location,
            Self::Meter => CostManagementGroupBy::Meter,
            Self::ResourceType => CostManagementGroupBy::ResourceType,
            Self::ServiceTier => CostManagementGroupBy::ServiceTier,
        }
    }

    #[must_use]
    pub const fn query_bucket(self) -> CostGroupingBucket {
        match self {
            Self::None | Self::ServiceName | Self::ResourceGroup => {
                CostGroupingBucket::ServiceAndResourceGroup
            }
            Self::Resource => CostGroupingBucket::ResourceAndMeter,
            Self::Location => CostGroupingBucket::LocationAndService,
            Self::Meter => CostGroupingBucket::MeterAndService,
            Self::ResourceType => CostGroupingBucket::ResourceTypeAndResourceGroup,
            Self::ServiceTier => CostGroupingBucket::ServiceTierAndService,
        }
    }

    /// Extract the display label for this dimension from a cost row.
    #[must_use]
    pub fn row_label(self, row: &AzureCostRow) -> String {
        match self {
            Self::None => "Total".to_owned(),
            Self::Resource => row
                .resource_name
                .clone()
                .or_else(|| {
                    row.resource_id
                        .as_deref()
                        .and_then(|id| parse_arm_resource_metadata(id).0)
                })
                .unwrap_or_else(|| "Unassigned".to_owned()),
            Self::ResourceGroup => row
                .resource_group
                .clone()
                .or_else(|| {
                    row.resource_id
                        .as_deref()
                        .and_then(|id| parse_arm_resource_metadata(id).2)
                })
                .unwrap_or_else(|| "Unassigned".to_owned()),
            Self::ServiceName => row
                .service_name
                .clone()
                .unwrap_or_else(|| "Unassigned".to_owned()),
            Self::Location => row
                .location
                .clone()
                .unwrap_or_else(|| "Unassigned".to_owned()),
            Self::Meter => row.meter.clone().unwrap_or_else(|| "Unassigned".to_owned()),
            Self::ResourceType => row
                .resource_type
                .clone()
                .or_else(|| {
                    row.resource_id
                        .as_deref()
                        .and_then(|id| parse_arm_resource_metadata(id).1)
                })
                .unwrap_or_else(|| "Unassigned".to_owned()),
            Self::ServiceTier => row
                .service_tier
                .clone()
                .unwrap_or_else(|| "Unassigned".to_owned()),
        }
    }
}
