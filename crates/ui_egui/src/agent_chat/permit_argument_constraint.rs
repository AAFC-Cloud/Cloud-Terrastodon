use facet::Facet;

/// Which parts of the reviewed call may change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case", traits(Default))]
#[repr(u8)]
pub(crate) enum PermitArgumentConstraint {
    #[default]
    Exact,
    /// Keep every other argument fixed. The selected argument must be a scalar
    /// text field, possibly encoded as a single-element CTMP argument list.
    Text {
        field: String,
        /// Empty permits any text in this field.
        starts_with: String,
    },
    Any,
    VaryFields {
        fields: Vec<String>,
    },
}
