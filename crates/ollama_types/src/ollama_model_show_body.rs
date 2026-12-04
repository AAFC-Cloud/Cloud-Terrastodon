use crate::OllamaModelName;
use facet::Facet;

/// Select model metadata for [POST /api/show](https://docs.ollama.com/api-reference/show-model-details).
#[derive(Facet)]
pub struct OllamaModelShowBody {
    pub model: OllamaModelName,
    /// Select the manifest for this runner when a tag serves multiple runners.
    #[facet(skip_serializing_if = Option::is_none)]
    pub runner: Option<String>,
}
