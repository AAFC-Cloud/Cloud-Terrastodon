use crate::OllamaModelName;
use crate::OllamaRunningModel;
use arbitrary::Arbitrary;
use facet::Facet;

/// The models in memory returned by [`GET /api/ps`](https://docs.ollama.com/api/ps).
#[derive(Debug, Default, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaRunningModelListResponse {
    pub models: Vec<OllamaRunningModel>,
}

impl OllamaRunningModelListResponse {
    /// Find the text context for a model when the matching runners agree.
    pub fn context_length(&self, model: &OllamaModelName) -> Option<u64> {
        let mut lengths = self
            .models
            .iter()
            .filter(|running| &running.name == model || &running.model == model)
            .filter_map(|running| running.context_length.filter(|&length| length > 0));
        let length = lengths.next()?;
        lengths.all(|other| other == length).then_some(length)
    }
}

cloud_terrastodon_registry::register_thing!(OllamaRunningModelListResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaRunningModelListResponse);
