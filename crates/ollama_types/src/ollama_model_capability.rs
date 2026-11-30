use arbitrary::Arbitrary;
use facet::Facet;

/// A capability advertised in [Ollama model metadata](https://github.com/ollama/ollama/blob/d0e848237/types/model/capability.go).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
#[repr(u8)]
pub enum OllamaModelCapability {
    Completion,
    Tools,
    Insert,
    Vision,
    Embedding,
    Thinking,
    Image,
    Audio,
    Decision,
    Speech,
    #[cfg(not(debug_assertions))]
    #[arbitrary(skip)]
    Unknown(String),
}

impl OllamaModelCapability {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Completion => "completion",
            Self::Tools => "tools",
            Self::Insert => "insert",
            Self::Vision => "vision",
            Self::Embedding => "embedding",
            Self::Thinking => "thinking",
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Decision => "decision",
            Self::Speech => "speech",
            #[cfg(not(debug_assertions))]
            Self::Unknown(value) => value,
        }
    }
}

impl TryFrom<String> for OllamaModelCapability {
    type Error = eyre::Report;

    fn try_from(value: String) -> eyre::Result<Self> {
        Ok(match value.as_str() {
            "completion" => Self::Completion,
            "tools" => Self::Tools,
            "insert" => Self::Insert,
            "vision" => Self::Vision,
            "embedding" => Self::Embedding,
            "thinking" => Self::Thinking,
            "image" => Self::Image,
            "audio" => Self::Audio,
            "decision" => Self::Decision,
            "speech" => Self::Speech,
            #[cfg(debug_assertions)]
            _ => unreachable!("unknown {} value {value:?}", std::any::type_name::<Self>()),
            #[cfg(not(debug_assertions))]
            _ => Self::Unknown(value),
        })
    }
}

impl From<&OllamaModelCapability> for String {
    fn from(value: &OllamaModelCapability) -> Self {
        value.as_str().to_owned()
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelCapability);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelCapability);
