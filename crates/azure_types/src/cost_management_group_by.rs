use crate::CostManagementQueryColumnType;
use crate::CostManagementQueryGrouping;
use arbitrary::Arbitrary;
use facet::Facet;

/// Grouping dimensions supported by Azure Cost Management Usage queries.
///
/// Official reference:
/// [Cost Management Query - Usage (2023-11-01) `QueryGrouping`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#querygrouping)
/// and [Grouping and filtering options](https://learn.microsoft.com/en-us/azure/cost-management-billing/costs/group-filter-data).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CostManagementGroupBy {
    /// Do not group by an additional dimension.
    #[default]
    None,
    /// Group by full ARM resource ID (`ResourceId`).
    Resource,
    /// Group by Azure resource group name (`ResourceGroupName`).
    ResourceGroup,
    /// Group by ARM resource type (`ResourceType`).
    ResourceType,
    /// Group by Azure service name (`ServiceName`).
    ServiceName,
    /// Group by Azure service tier (`ServiceTier`).
    ServiceTier,
    /// Group by Azure resource location (`ResourceLocation`).
    Location,
    /// Group by billing meter name (`Meter`).
    Meter,
    /// Group by billing meter category (`MeterCategory`).
    MeterCategory,
    /// Group by charge type (`ChargeType`).
    ChargeType,
    /// Group by Azure subscription ID (`SubscriptionId`).
    Subscription,
}

impl CostManagementGroupBy {
    /// Return the documented Azure Cost Management dimension column name,
    /// or `None` for [`Self::None`].
    #[must_use]
    pub const fn dimension_name(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Resource => Some("ResourceId"),
            Self::ResourceGroup => Some("ResourceGroupName"),
            Self::ResourceType => Some("ResourceType"),
            Self::ServiceName => Some("ServiceName"),
            Self::ServiceTier => Some("ServiceTier"),
            Self::Location => Some("ResourceLocation"),
            Self::Meter => Some("Meter"),
            Self::MeterCategory => Some("MeterCategory"),
            Self::ChargeType => Some("ChargeType"),
            Self::Subscription => Some("SubscriptionId"),
        }
    }

    /// Convert to a [`CostManagementQueryGrouping`] payload for a Cost Management query.
    #[must_use]
    pub fn to_query_grouping(&self) -> Option<CostManagementQueryGrouping> {
        self.dimension_name()
            .map(|name| CostManagementQueryGrouping {
                name: name.to_owned(),
                kind: CostManagementQueryColumnType::Dimension,
            })
    }
}

cloud_terrastodon_registry::register_thing!(CostManagementGroupBy);
cloud_terrastodon_registry::register_arbitrary!(CostManagementGroupBy);
