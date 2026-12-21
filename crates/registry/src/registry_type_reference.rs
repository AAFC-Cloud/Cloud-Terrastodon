use crate::RegisteredShape;
use facet::Facet;

/// A named use of a type in a field, enum payload, wrapper, or signature.
#[derive(Debug, Clone, Facet)]
pub struct RegistryTypeReference {
    pub owner: RegisteredShape,
    pub name: String,
    pub usage: String,
    pub module: Option<String>,
}

impl RegistryTypeReference {
    pub(crate) fn new(owner: RegisteredShape, usage: String) -> Self {
        Self {
            owner,
            name: owner.shape().type_name().to_string(),
            usage,
            module: owner.shape().module_path.map(str::to_string),
        }
    }
}
