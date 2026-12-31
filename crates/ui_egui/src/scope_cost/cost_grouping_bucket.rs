use cloud_terrastodon_azure::CostManagementGroupBy;

/// Coalesced Cost Management query grouping bucket (at most 2 dimensions per Azure API rules).
///
/// Coalescing `None`, `ServiceName`, and `ResourceGroup` onto `ServiceAndResourceGroup`
/// allows switching between those views and clicking Service/Resource Group breakdowns
/// without issuing redundant Cost Management queries.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum CostGroupingBucket {
    ServiceAndResourceGroup,
    ResourceAndMeter,
    LocationAndService,
    MeterAndService,
    ResourceTypeAndResourceGroup,
    ServiceTierAndService,
}

impl CostGroupingBucket {
    #[must_use]
    pub const fn api_groupings(self) -> &'static [CostManagementGroupBy] {
        match self {
            Self::ServiceAndResourceGroup => &[
                CostManagementGroupBy::ServiceName,
                CostManagementGroupBy::ResourceGroup,
            ],
            Self::ResourceAndMeter => &[
                CostManagementGroupBy::Resource,
                CostManagementGroupBy::Meter,
            ],
            Self::LocationAndService => &[
                CostManagementGroupBy::Location,
                CostManagementGroupBy::ServiceName,
            ],
            Self::MeterAndService => &[
                CostManagementGroupBy::Meter,
                CostManagementGroupBy::ServiceName,
            ],
            Self::ResourceTypeAndResourceGroup => &[
                CostManagementGroupBy::ResourceType,
                CostManagementGroupBy::ResourceGroup,
            ],
            Self::ServiceTierAndService => &[
                CostManagementGroupBy::ServiceTier,
                CostManagementGroupBy::ServiceName,
            ],
        }
    }
}
