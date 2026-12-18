use facet::Facet;

/// Authoring accepts registered paths or aliases. Compilation resolves them to
/// operation identities. Only an explicit wildcard follows future registrations.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum RuleCommandSelection {
    Any,
    Only(Vec<String>),
}
