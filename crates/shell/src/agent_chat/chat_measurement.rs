use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaModelShowRequest;
use cloud_terrastodon_ollama::OllamaRunningModelListRequest;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use facet::Facet;

/// Record what was loaded at inference time. Offline history reads never start Ollama.
#[derive(Clone, Debug, Default, Facet)]
pub struct ChatMeasurement {
    pub model_maximum: Option<u64>,
    pub loaded_context: Option<u64>,
    pub prompt_tokens: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub eval_nanos: Option<u64>,
    pub generated_tokens: Option<u64>,
}

impl ChatMeasurement {
    pub(super) async fn capture(
        response: &OllamaChatResponse,
        executor: &CloudTerrastodonExecutor,
    ) -> Self {
        let mut result = Self {
            prompt_tokens: response.prompt_eval_count,
            generated_tokens: response.eval_count,
            eval_nanos: response
                .eval_duration
                .and_then(|d| d.as_nanos().try_into().ok()),
            ..Self::default()
        };
        if let Ok(server) = OllamaServerUrl::local() {
            let model = response.model.clone();
            let show = OllamaModelShowRequest {
                server: server.clone(),
                model: model.clone(),
                runner: None,
            };
            let running = OllamaRunningModelListRequest { server };
            if let Ok(metadata) = show.execute(executor).await {
                result.model_maximum = metadata.maximum_context();
            }
            if let Ok(loaded) = running.execute(executor).await {
                result.loaded_context = loaded.context_length(&model);
            }
        }
        result
    }
}
