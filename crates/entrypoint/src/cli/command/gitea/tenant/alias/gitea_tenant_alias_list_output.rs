use cloud_terrastodon_gitea::GiteaInstanceUrl;
use cloud_terrastodon_gitea::GiteaTenantAlias;
use facet::Facet;
use std::collections::HashMap;

/// Output of `ct gitea tenant alias list`, returning either aliases for a single
/// tenant or the map of aliases across all tracked tenants.
#[derive(Facet, Debug, Clone)]
#[facet(untagged)]
#[repr(u8)]
pub enum GiteaTenantAliasListOutput {
    ForTenant(Vec<GiteaTenantAlias>),
    AllTenants(HashMap<GiteaInstanceUrl, Vec<GiteaTenantAlias>>),
}
