use facet::Facet;
/// The authorization boundary currently being evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum RulePhase {
    Admission,
    Disclosure,
}
cloud_terrastodon_registry::register_thing!(RulePhase);
