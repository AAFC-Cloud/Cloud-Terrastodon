use super::ChatMeasurement;
use super::ChatModelBackend;
use super::ChatModelEntry;
use super::ChatModelTurnResponse;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaChatRequest;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaRunningModelListRequest;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eyre::Result;
use eyre::ensure;
use std::future::Future;
use std::pin::Pin;
use tracing::debug;

/// Built-in [`ChatModelBackend`] talking to the local Ollama HTTP daemon.
#[derive(Debug, Clone)]
pub struct OllamaChatModelBackend {
    pub server: OllamaServerUrl,
}

impl OllamaChatModelBackend {
    pub fn local() -> Result<Self> {
        Ok(Self {
            server: OllamaServerUrl::local()?,
        })
    }
}

impl ChatModelBackend for OllamaChatModelBackend {
    fn provider_id(&self) -> &str {
        "Ollama"
    }

    fn list_models<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
        refresh: bool,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ChatModelEntry>>> + Send + 'a>> {
        Box::pin(async move {
            let (models, running) = executor
                .join2(
                    async |child| {
                        OllamaModelListRequest {
                            server: self.server.clone(),
                        }
                        .execute(&child)
                        .with_invalidation(refresh)
                        .await
                    },
                    async |child| {
                        let runners = OllamaRunningModelListRequest {
                            server: self.server.clone(),
                        }
                        .execute(&child)
                        .await;
                        eyre::Ok(runners.unwrap_or_else(|error| {
                            debug!(%error, "Could not read Ollama runner context");
                            OllamaRunningModelListResponse::default()
                        }))
                    },
                )
                .await?;
            Ok(models
                .into_iter()
                .map(|model| {
                    let loaded = running.context_length(&model.name);
                    ChatModelEntry::from_ollama(model, None, loaded, None)
                })
                .collect())
        })
    }

    fn stream_chat<'a>(
        &'a self,
        body: OllamaChatBody,
        executor: &'a CloudTerrastodonExecutor,
        on_delta: &'a mut (dyn FnMut(&str) -> Result<()> + Send),
    ) -> Pin<Box<dyn Future<Output = Result<ChatModelTurnResponse>> + Send + 'a>> {
        Box::pin(async move {
            let request = OllamaChatRequest {
                server: self.server.clone(),
                model: body.model,
                messages: body.messages,
                tools: body.tools,
                options: body.options,
            };
            let response = request
                .receive(executor, |frame| on_delta(&frame.message.content))
                .await?;
            ensure!(
                response.done && response.message.role == OllamaMessageRole::Assistant,
                "Incomplete assistant response"
            );
            let measurement = ChatMeasurement::capture(&response, executor).await;
            Ok(ChatModelTurnResponse {
                message: response.message,
                done_reason: response.done_reason,
                measurement,
            })
        })
    }
}
