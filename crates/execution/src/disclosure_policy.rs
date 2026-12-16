use facet::Facet;

/// Ordered disclosure ceiling. Combining policies always keeps the stricter one.
#[derive(Debug, Clone, Copy, PartialOrd, Ord, Default, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DisclosurePolicy {
    #[default]
    ModelVisible,
    Hidden,
}

cloud_terrastodon_registry::register_thing!(DisclosurePolicy);
