use crate::RegisteredShape;
use crate::RegistryTypeKind;
use facet::Facet;

/// A reachable Facet type. Only a Thing has a value registration site.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeEntry {
    pub shape: RegisteredShape,
    pub name: String,
    pub qualified_name: String,
    pub kind: RegistryTypeKind,
    pub module: Option<String>,
    pub registration: Option<String>,
    pub references: usize,
    pub description: String,
}
crate::register_thing!(RegistryTypeEntry);
