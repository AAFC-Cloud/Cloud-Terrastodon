use crate::OllamaModelCapability;
use crate::OllamaModelDetails;
use crate::OllamaModelName;
use crate::OllamaRemoteHostUrl;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;

/// A model manifest listed by [`GET /api/tags`](https://docs.ollama.com/api/tags).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModel {
    pub name: OllamaModelName,
    pub model: OllamaModelName,
    pub modified_at: Timestamp,
    /// Manifest size in bytes.
    pub size: u64,
    pub digest: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub details: Option<OllamaModelDetails>,
    /// Available in server versions that advertise model capabilities.
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub capabilities: Vec<OllamaModelCapability>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub remote_model: Option<OllamaModelName>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub remote_host: Option<OllamaRemoteHostUrl>,
}

cloud_terrastodon_registry::register_thing!(OllamaModel);
cloud_terrastodon_registry::register_arbitrary!(OllamaModel);
