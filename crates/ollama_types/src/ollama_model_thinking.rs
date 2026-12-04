use crate::OllamaModelThinkingValue;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;

/// Thinking controls and their default in [Ollama model details](https://docs.ollama.com/api-reference/show-model-details).
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelThinking {
    pub values: Vec<OllamaModelThinkingValue>,
    pub default: OllamaModelThinkingValue,
}

impl<'a> Arbitrary<'a> for OllamaModelThinking {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let default = OllamaModelThinkingValue::arbitrary(input)?;
        let values = match &default {
            OllamaModelThinkingValue::Enabled(_) => vec![
                OllamaModelThinkingValue::Enabled(false),
                OllamaModelThinkingValue::Enabled(true),
            ],
            OllamaModelThinkingValue::Level(_) => vec![default.clone()],
        };
        Ok(Self { values, default })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelThinking);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelThinking);
