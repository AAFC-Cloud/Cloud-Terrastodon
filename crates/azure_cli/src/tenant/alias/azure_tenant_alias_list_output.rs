use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantId;
use facet::Facet;
use std::collections::HashMap;

/// Output of listing tracked Azure tenant aliases for one tenant or all tenants.
#[derive(Debug, Clone, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub enum AzureTenantAliasListOutput {
    ForTenant(Vec<AzureTenantAlias>),
    All(HashMap<AzureTenantId, Vec<AzureTenantAlias>>),
}

cloud_terrastodon_registry::register_thing!(AzureTenantAliasListOutput);
