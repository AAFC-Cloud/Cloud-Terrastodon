use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[repr(u8)]
pub enum NavEntrySource {
    BuiltIn,
    UserPinned,
    ModContributed { mod_key: String },
}
cloud_terrastodon_registry::register_thing!(NavEntrySource);
