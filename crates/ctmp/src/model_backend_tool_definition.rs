use facet::Facet;

/// One callable tool schema offered to a CTMP model backend.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendToolDefinition {
    pub name: String,
    pub description: String,
    /// JSON Schema object describing the function arguments.
    pub parameters_json: String,
}
