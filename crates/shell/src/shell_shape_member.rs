use crate::ShellShapeType;
use facet::Facet;

/// A named field, variant, or component in a reflected type.
#[derive(Facet)]
pub struct ShellShapeMember {
    pub name: String,
    pub type_name: String,
    // The schema producer assigns indices within one shape result. The CLI
    // representation keeps only the field and its human-readable type name.
    #[facet(skip)]
    described_type_index: Option<usize>,
}

impl ShellShapeMember {
    pub(crate) fn new(
        name: String,
        type_name: String,
        described_type_index: Option<usize>,
    ) -> Self {
        Self {
            name,
            type_name,
            described_type_index,
        }
    }

    /// Locate this member's type description within the same shape result.
    pub fn described_type<'a>(&self, types: &'a [ShellShapeType]) -> Option<&'a ShellShapeType> {
        types
            .get(self.described_type_index?)
            .filter(|description| description.type_name == self.type_name)
    }
}
