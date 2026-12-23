use crate::ModelBackendRole;
use crate::ModelBackendToolCall;
use facet::Facet;

/// One message exchanged with a CTMP model backend.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendMessage {
    pub role: ModelBackendRole,
    #[facet(default)]
    pub content: String,
    #[facet(default)]
    pub thinking: Option<String>,
    #[facet(default)]
    pub tool_calls: Vec<ModelBackendToolCall>,
    #[facet(default)]
    pub tool_call_id: Option<String>,
    #[facet(default)]
    pub tool_name: Option<String>,
    #[facet(default)]
    pub images_base64: Vec<String>,
}
