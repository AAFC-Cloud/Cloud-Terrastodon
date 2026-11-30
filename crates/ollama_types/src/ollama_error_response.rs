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

cloud_terrastodon_registry::register_thing!(OllamaErrorResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaErrorResponse);
