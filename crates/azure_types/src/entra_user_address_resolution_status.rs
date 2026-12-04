use facet::Facet;

/// Whether an address identifies exactly one user in the selected directory.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum EntraUserAddressResolutionStatus {
    Matched,
    Unresolved,
    Ambiguous,
}

cloud_terrastodon_registry::register_thing!(EntraUserAddressResolutionStatus);
