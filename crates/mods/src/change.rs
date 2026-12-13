use facet::Facet;

/// Every target includes the exact executable digest, even for bulk edits.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum Change {
    Permit(String),
    Revoke(String),
    Activate(String),
    Deactivate(String),
    Remove(String),
}
