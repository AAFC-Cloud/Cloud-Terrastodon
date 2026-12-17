use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[repr(u8)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}
cloud_terrastodon_registry::register_thing!(SplitDirection);
