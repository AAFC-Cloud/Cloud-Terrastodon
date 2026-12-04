use arbitrary::Arbitrary;
use facet::Facet;

/// A child manifest returned by [Ollama's model details response](https://github.com/ollama/ollama/blob/d0e848237/api/types.go#L951-L957).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelManifestSummary {
    #[facet(default)]
    pub digest: Option<String>,
    #[facet(default)]
    pub runner: Option<String>,
    #[facet(default)]
    pub format: Option<String>,
    #[facet(default)]
    pub selected: bool,
}

cloud_terrastodon_registry::register_thing!(OllamaModelManifestSummary);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelManifestSummary);
