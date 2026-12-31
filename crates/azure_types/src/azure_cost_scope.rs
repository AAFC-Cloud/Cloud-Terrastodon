use crate::AzureResourceGroupId;
use crate::AzureTenantId;
use crate::ManagementGroupId;
use crate::SubscriptionId;
use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;

/// ARM scope for Azure Cost Management queries, forecasts, budgets, and alerts.
///
/// Official references:
/// - [Cost Management Query scopes (2023-11-01)](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#uri-parameters)
/// - [Consumption Budgets scopes (2023-05-01)](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#uri-parameters)
/// - [Cost Management Alerts scopes (2021-10-01)](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01#uri-parameters)
#[derive(Debug, Clone, Eq, PartialEq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum AzureCostScope {
    /// The tenant's root management group, whose management group ID equals the tenant ID.
    TenantRootManagementGroup(AzureTenantId),
    /// An explicit Azure management group scope.
    ManagementGroup(ManagementGroupId),
    /// An Azure subscription scope.
    Subscription(SubscriptionId),
    /// An Azure resource group scope.
    ResourceGroup(AzureResourceGroupId),
}

impl AzureCostScope {
    /// Return the ARM scope path without a leading slash for URL assembly.
    pub fn arm_scope_path(&self) -> String {
        match self {
            Self::TenantRootManagementGroup(tenant_id) => {
                format!("providers/Microsoft.Management/managementGroups/{tenant_id}")
            }
            Self::ManagementGroup(group) => {
                format!(
                    "providers/Microsoft.Management/managementGroups/{}",
                    group.name()
                )
            }
            Self::Subscription(subscription_id) => format!("subscriptions/{subscription_id}"),
            Self::ResourceGroup(resource_group) => format!(
                "subscriptions/{}/resourceGroups/{}",
                resource_group.subscription_id, resource_group.resource_group_name
            ),
        }
    }

    /// Return the individual ARM URL path segments for this scope.
    pub fn arm_path_segments(&self) -> Vec<String> {
        match self {
            Self::TenantRootManagementGroup(tenant_id) => vec![
                "providers".to_owned(),
                "Microsoft.Management".to_owned(),
                "managementGroups".to_owned(),
                tenant_id.to_string(),
            ],
            Self::ManagementGroup(group) => vec![
                "providers".to_owned(),
                "Microsoft.Management".to_owned(),
                "managementGroups".to_owned(),
                group.name().to_owned(),
            ],
            Self::Subscription(subscription_id) => {
                vec!["subscriptions".to_owned(), subscription_id.to_string()]
            }
            Self::ResourceGroup(resource_group) => vec![
                "subscriptions".to_owned(),
                resource_group.subscription_id.to_string(),
                "resourceGroups".to_owned(),
                resource_group.resource_group_name.to_string(),
            ],
        }
    }

    /// Return human-readable, case-normalized scope hierarchy segments for cache keys.
    ///
    /// Callers in the SDK crate should sanitize dynamic segments with
    /// `pathing::sanitize_windows_path_component` before joining them into a `CacheKey`.
    pub fn cache_scope_segments(&self) -> Vec<String> {
        match self {
            Self::TenantRootManagementGroup(tenant_id) => {
                vec!["management-groups".to_owned(), tenant_id.to_string()]
            }
            Self::ManagementGroup(group) => vec![
                "management-groups".to_owned(),
                group.name().to_ascii_lowercase(),
            ],
            Self::Subscription(subscription_id) => {
                vec!["subscriptions".to_owned(), subscription_id.to_string()]
            }
            Self::ResourceGroup(resource_group) => vec![
                "subscriptions".to_owned(),
                resource_group.subscription_id.to_string(),
                "resource-groups".to_owned(),
                resource_group
                    .resource_group_name
                    .to_ascii_lowercase()
                    .to_string(),
            ],
        }
    }
}

impl fmt::Display for AzureCostScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}", self.arm_scope_path())
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostScope);
cloud_terrastodon_registry::register_arbitrary!(AzureCostScope);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AzureResourceGroupName;
    use crate::slug::Slug;
    use uuid::Uuid;

    #[test]
    fn formats_arm_scope_paths_without_leading_slash() -> eyre::Result<()> {
        let tenant = AzureTenantId::new(Uuid::nil());
        assert_eq!(
            AzureCostScope::TenantRootManagementGroup(tenant).arm_scope_path(),
            "providers/Microsoft.Management/managementGroups/00000000-0000-0000-0000-000000000000"
        );

        let mg = ManagementGroupId::from_name("platform-root");
        assert_eq!(
            AzureCostScope::ManagementGroup(mg).arm_scope_path(),
            "providers/Microsoft.Management/managementGroups/platform-root"
        );

        let sub = SubscriptionId::new(Uuid::nil());
        assert_eq!(
            AzureCostScope::Subscription(sub).arm_scope_path(),
            "subscriptions/00000000-0000-0000-0000-000000000000"
        );

        let rg = AzureResourceGroupId::new(sub, AzureResourceGroupName::try_new("App-Prod")?);
        assert_eq!(
            AzureCostScope::ResourceGroup(rg).arm_scope_path(),
            "subscriptions/00000000-0000-0000-0000-000000000000/resourceGroups/App-Prod"
        );
        Ok(())
    }

    #[test]
    fn cache_scope_segments_normalize_arm_name_casing() -> eyre::Result<()> {
        let sub = SubscriptionId::new(Uuid::nil());
        let upper = AzureCostScope::ResourceGroup(AzureResourceGroupId::new(
            sub,
            AzureResourceGroupName::try_new("My-RG")?,
        ));
        let lower = AzureCostScope::ResourceGroup(AzureResourceGroupId::new(
            sub,
            AzureResourceGroupName::try_new("my-rg")?,
        ));
        assert_eq!(upper.cache_scope_segments(), lower.cache_scope_segments());
        Ok(())
    }
}
