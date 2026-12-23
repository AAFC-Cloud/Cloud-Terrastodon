use crate::ModelBackendMessage;
use crate::ModelBackendToolDefinition;
use facet::Facet;

/// One chat inference turn requested from a CTMP model backend provider.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendChatRequest {
    pub model: String,
    pub messages: Vec<ModelBackendMessage>,
    #[facet(default)]
    pub tools: Vec<ModelBackendToolDefinition>,
    #[facet(default)]
    pub context_tokens: Option<u64>,
}
