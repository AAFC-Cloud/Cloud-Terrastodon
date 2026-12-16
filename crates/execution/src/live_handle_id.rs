use facet::Facet;
use std::fmt;
use uuid::Uuid;

/// Opaque registry key. Possession alone does not establish a valid lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(transparent)]
pub struct LiveHandleId(pub Uuid);

impl LiveHandleId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for LiveHandleId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for LiveHandleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

cloud_terrastodon_registry::register_thing!(LiveHandleId);
