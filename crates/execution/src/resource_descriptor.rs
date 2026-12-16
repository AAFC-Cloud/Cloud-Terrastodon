use crate::{CallerPrincipal, LiveHandleId, ResourceCapabilityRight, ResourceKind};
use facet::Facet;

/// Resource identity, ownership and rights at the time of observation.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ResourceDescriptor {
    pub kind: ResourceKind,
    pub id: String,
    pub owner: CallerPrincipal,
    #[facet(default)]
    pub live_handle_id: Option<LiveHandleId>,
    #[facet(default)]
    pub generation: u64,
    #[facet(default)]
    pub rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub required_rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub revoked: bool,
    #[facet(default)]
    pub label: Option<String>,
}

cloud_terrastodon_registry::register_thing!(ResourceDescriptor);
