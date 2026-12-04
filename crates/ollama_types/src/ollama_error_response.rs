use crate::OllamaSignInUrl;
use arbitrary::Arbitrary;
use facet::Facet;

/// An [Ollama API error](https://docs.ollama.com/api/errors) sent as JSON or as an NDJSON frame.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaErrorResponse {
    pub error: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub signin_url: Option<OllamaSignInUrl>,
}

impl OllamaErrorResponse {
    /// Display the daemon's message without its sign-in URL or terminal control characters.
    pub fn message_for_display(&self) -> String {
        self.error.replace(char::is_control, " ")
    }
}

cloud_terrastodon_registry::register_thing!(OllamaErrorResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaErrorResponse);
