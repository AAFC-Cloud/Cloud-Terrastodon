use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use teamy_tracing::DiagnosticReport;

/// Result of a background Ollama model-inventory or server-start task, with
/// any failure already logged inside the task's `background_work` span.
pub(super) enum AgentChatModelLoadOutcome {
    Loaded(Vec<OllamaModel>, OllamaRunningModelListResponse),
    Offline,
    Failed(DiagnosticReport),
}
