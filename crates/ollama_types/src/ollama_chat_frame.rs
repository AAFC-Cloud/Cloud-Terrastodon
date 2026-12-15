use crate::OllamaChatResponse;
use crate::OllamaErrorResponse;
use facet::Facet;

/// One frame of an [Ollama chat stream](https://docs.ollama.com/api/errors#errors-that-occur-while-streaming).
#[derive(Debug, Clone, PartialEq, Facet)]
#[facet(untagged)]
#[repr(u8)]
pub enum OllamaChatFrame {
    Error(OllamaErrorResponse),
    Response(Box<OllamaChatResponse>),
}

cloud_terrastodon_registry::register_thing!(OllamaChatFrame);
