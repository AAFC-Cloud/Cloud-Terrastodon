use super::ChatModelEntry;
use super::ChatModelTurnResponse;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use eyre::Result;
use std::future::Future;
use std::pin::Pin;

/// Unified host interface for chat inference backends (built-in Ollama and CTMP v3 model mods).
pub trait ChatModelBackend: Send + Sync {
    /// Human-readable backend name used in diagnostics and error messages.
    fn provider_id(&self) -> &str;

    /// List models currently available from this backend.
    fn list_models<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
        refresh: bool,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ChatModelEntry>>> + Send + 'a>>;

    /// Stream one chat completion turn, invoking `on_delta` for incremental assistant text.
    fn stream_chat<'a>(
        &'a self,
        body: OllamaChatBody,
        executor: &'a CloudTerrastodonExecutor,
        on_delta: &'a mut (dyn FnMut(&str) -> Result<()> + Send),
    ) -> Pin<Box<dyn Future<Output = Result<ChatModelTurnResponse>> + Send + 'a>>;
}
