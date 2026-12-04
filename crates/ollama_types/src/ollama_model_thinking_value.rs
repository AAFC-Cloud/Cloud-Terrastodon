use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;

/// A boolean control or named thinking level in [Ollama model details](https://docs.ollama.com/api-reference/show-model-details).
#[derive(Debug, Clone, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub enum OllamaModelThinkingValue {
    Enabled(bool),
    Level(String),
}

impl<'a> Arbitrary<'a> for OllamaModelThinkingValue {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        if input.arbitrary()? {
            Ok(Self::Enabled(input.arbitrary()?))
        } else {
            Ok(Self::Level(
                input.choose(&["low", "medium", "high"])?.to_string(),
            ))
        }
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelThinkingValue);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelThinkingValue);
