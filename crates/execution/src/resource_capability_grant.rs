use crate::{LiveHandleId, ResourceCapabilityRight, ResourceDescriptor, ResourceKind};
use facet::Facet;

/// Rights scoped to a resource class and optional identity and lease constraints.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ResourceCapabilityGrant {
    pub kind: ResourceKind,
    #[facet(default)]
    pub id: Option<String>,
    #[facet(default)]
    pub allowed_rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub live_handle_id: Option<LiveHandleId>,
    #[facet(default)]
    pub generation: Option<u64>,
    #[facet(default)]
    pub delegatable: bool,
}

impl ResourceCapabilityGrant {
    pub fn covers(&self, r: &ResourceDescriptor) -> bool {
        !r.revoked
            && self.kind == r.kind
            && self.id.as_ref().is_none_or(|id| id == &r.id)
            && self
                .live_handle_id
                .is_none_or(|id| Some(id) == r.live_handle_id)
            && self.generation.is_none_or(|g| g == r.generation)
            && if r.required_rights.is_empty() {
                r.rights.is_empty()
                    || r.rights
                        .iter()
                        .any(|right| self.allowed_rights.contains(right))
            } else {
                r.required_rights
                    .iter()
                    .all(|right| self.allowed_rights.contains(right))
            }
    }
}

cloud_terrastodon_registry::register_thing!(ResourceCapabilityGrant);

#[test]
fn grants_require_every_right_and_the_current_generation() {
    use crate::CallerPrincipal;
    use ResourceCapabilityRight::{Read, Write};
    let id = LiveHandleId::new();
    let grant = ResourceCapabilityGrant {
        kind: ResourceKind::LiveFileHandle,
        id: Some("file".into()),
        allowed_rights: vec![Read],
        live_handle_id: Some(id),
        generation: Some(1),
        delegatable: false,
    };
    let mut resource = ResourceDescriptor {
        kind: grant.kind,
        id: "file".into(),
        owner: CallerPrincipal::Human,
        live_handle_id: Some(id),
        generation: 1,
        rights: vec![Read, Write],
        required_rights: vec![Read, Write],
        revoked: false,
        label: None,
    };
    assert!(!grant.covers(&resource));
    resource.required_rights.pop();
    assert!(grant.covers(&resource));
    resource.generation = 2;
    assert!(!grant.covers(&resource));
    resource.generation = 1;
    resource.revoked = true;
    assert!(!grant.covers(&resource));
}
