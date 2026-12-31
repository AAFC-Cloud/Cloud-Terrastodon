use crate::ShellEntraGroupSummary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::EntraGroup;
use cloud_terrastodon_azure::EntraGroupId;
use facet::Facet;
use std::sync::Arc;

/// Stored group records and their originating account, with IDs for shell pipelines.
#[derive(Debug, Facet)]
pub struct ShellEntraGroupSelection<T = EntraGroup> {
    // The constructor keeps the direct pipeline fields consistent with the records and account.
    tenant_id: AzureTenantId,
    group_ids: Vec<EntraGroupId>,
    groups: Vec<Arc<T>>,
    account: AzureBearerAuthenticationSelection,
}

cloud_terrastodon_registry::register_thing!(ShellEntraGroupSelection);
cloud_terrastodon_registry::register_thing!(ShellEntraGroupSelection<ShellEntraGroupSummary>);

impl ShellEntraGroupSelection {
    pub fn new(account: AzureBearerAuthenticationSelection, groups: Vec<Arc<EntraGroup>>) -> Self {
        Self {
            tenant_id: account.tenant_id,
            group_ids: groups.iter().map(|group| group.id).collect(),
            groups,
            account,
        }
    }

    pub fn into_demo_selection(self) -> ShellEntraGroupSelection<ShellEntraGroupSummary> {
        ShellEntraGroupSelection {
            tenant_id: self.tenant_id,
            group_ids: self.group_ids,
            groups: self
                .groups
                .iter()
                .map(|group| Arc::new(ShellEntraGroupSummary::from(group.as_ref())))
                .collect(),
            account: self.account,
        }
    }
}

impl<T> ShellEntraGroupSelection<T> {
    pub(crate) fn contains_group(&self, id: EntraGroupId) -> bool {
        self.group_ids.contains(&id)
    }

    pub fn groups(&self) -> &[Arc<T>] {
        &self.groups
    }

    pub fn account(&self) -> AzureBearerAuthenticationSelection {
        self.account
    }
}
