use crate::NavigationAddress;
use facet::Facet;

/// A label and exactly one validated, read-only destination.
#[derive(Clone, Debug, Facet, Eq, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct Favorite {
    pub name: String,
    pub address: NavigationAddress,
}
cloud_terrastodon_registry::register_thing!(Favorite);
