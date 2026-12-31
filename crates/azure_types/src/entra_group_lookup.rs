use crate::EntraGroup;
use crate::EntraGroupId;
use facet::Facet;
use std::sync::Arc;

/// One [Graph batch response](https://learn.microsoft.com/graph/json-batching#processing-the-json-batch-response)
/// for an explicitly requested group. Failed rows never carry an unreviewed error body.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum EntraGroupLookup {
    Found(Arc<EntraGroup>),
    Missing(EntraGroupId),
    Denied(EntraGroupId),
    Failed { id: EntraGroupId, status: u16 },
}
impl EntraGroupLookup {
    pub fn id(&self) -> EntraGroupId {
        match self {
            Self::Found(g) => g.id,
            Self::Missing(id) | Self::Denied(id) | Self::Failed { id, .. } => *id,
        }
    }
    pub fn group(&self) -> Option<&Arc<EntraGroup>> {
        match self {
            Self::Found(group) => Some(group),
            _ => None,
        }
    }
}
cloud_terrastodon_registry::register_thing!(EntraGroupLookup);
