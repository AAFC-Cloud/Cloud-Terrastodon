use facet::Facet;

/// An operation a grant may authorize on a resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResourceCapabilityRight {
    Read,
    Write,
    CreateNew,
    Append,
    Seek,
    Subscribe,
    Control,
    Approve,
    Revoke,
    Delegate,
}

cloud_terrastodon_registry::register_thing!(ResourceCapabilityRight);
