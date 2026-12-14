use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use eyre::Result;

/// Advertise and dispatch the tools available to an Ollama conversation turn.
///
/// The handler owns argument validation and operation approval. The conversation
/// admits only advertised names and associates the result with the original call.
pub trait OllamaToolHandler: Send + Sync {
    /// A chat can expose the completed prefix during a tool batch.
    fn context(&self) -> Option<&crate::OllamaContext> {
        None
    }

    /// A handler can classify a call without changing the text returned to the model.
    fn invoke_classified<'a>(
        &'a self,
        call: &'a OllamaToolCall,
        executor: &'a CloudTerrastodonExecutor,
        _outcome: &'a mut crate::OllamaToolOutcome,
    ) -> ExecutionFuture<'a, String> {
        self.invoke(call, executor)
    }

    fn definitions(&self) -> Result<Vec<OllamaToolDefinition>>;

    /// Return the text the model should receive as the tool result. An ordinary
    /// denial can be returned as result text so the model can respond to it.
    fn invoke<'a>(
        &'a self,
        call: &'a OllamaToolCall,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, String>;
}
