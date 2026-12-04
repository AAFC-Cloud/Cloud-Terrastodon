use crate::OllamaModelDetails;
use crate::OllamaModelName;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;

/// One loaded model returned by [`GET /api/ps`](https://docs.ollama.com/api/ps).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaRunningModel {
    pub name: OllamaModelName,
    pub model: OllamaModelName,
    pub size: u64,
    pub digest: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub details: Option<OllamaModelDetails>,
    pub expires_at: Timestamp,
    pub size_vram: u64,
    /// The loaded context window in tokens. Older servers may omit it.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub context_length: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub runner: Option<String>,
}

cloud_terrastodon_registry::register_thing!(OllamaRunningModel);
cloud_terrastodon_registry::register_arbitrary!(OllamaRunningModel);
