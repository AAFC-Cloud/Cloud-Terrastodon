use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use teamy_tracing::DiagnosticReport;

/// Outcome of the local Ollama half of a model-catalogue refresh.
pub(super) enum AgentChatOllamaLoadStatus {
    Loaded(Vec<OllamaModel>, OllamaRunningModelListResponse),
    Offline,
    Failed(DiagnosticReport),
}
