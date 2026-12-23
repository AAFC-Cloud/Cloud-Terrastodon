use facet::Facet;

/// One structured tool invocation emitted by an assistant turn.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendToolCall {
    #[facet(default)]
    pub id: Option<String>,
    pub name: String,
    /// JSON object encoding the tool arguments.
    pub arguments_json: String,
}
