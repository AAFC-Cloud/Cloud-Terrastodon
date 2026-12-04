use crate::resource_group_filters::ResourceGroupFilters;
use cloud_terrastodon_azure::SubscriptionId;
use std::collections::HashMap;

/// Filters for the resource-group inventory.
#[derive(Default)]
pub(crate) struct ResourceGroupBrowser {
    pub filters: ResourceGroupFilters,
    pub subscription_filters: HashMap<SubscriptionId, ResourceGroupFilters>,
}
