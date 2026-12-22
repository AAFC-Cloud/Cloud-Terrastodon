use crate::RegistryFunctionEntry;
use crate::RegistryOperationEntry;
use crate::RegistryTypeContract;
use crate::RegistryTypeEntry;
use crate::RegistryTypeMember;
use crate::RegistryTypeReference;
use facet::Facet;

/// One reflected definition and the other linked types that refer to it.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeDefinition {
    pub entry: RegistryTypeEntry,
    pub documentation: String,
    pub operations: Vec<RegistryOperationEntry>,
    pub members: Vec<RegistryTypeMember>,
    /// Registered functions taking this type as input.
    pub functions: Vec<RegistryFunctionEntry>,
    /// Trait implementations and typed capabilities registered for this type.
    pub contracts: Vec<RegistryTypeContract>,
    pub references: Vec<RegistryTypeReference>,
}
crate::register_thing!(RegistryTypeDefinition);
