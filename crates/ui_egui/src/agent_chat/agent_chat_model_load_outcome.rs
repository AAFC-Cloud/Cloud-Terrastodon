use super::agent_chat_ollama_load_status::AgentChatOllamaLoadStatus;
use cloud_terrastodon_shell::agent_chat::ChatModelEntry;
use teamy_tracing::DiagnosticReport;

/// Combined result of a background model-inventory refresh across local Ollama
/// and every active CTMP v3 model-backend mod, with failures already logged
/// inside the task's `background_work` span.
pub(super) struct AgentChatModelLoadOutcome {
    pub ollama: AgentChatOllamaLoadStatus,
    pub ctmp_models: Vec<ChatModelEntry>,
    pub ctmp_errors: Vec<(String, DiagnosticReport)>,
}
