use crate::OllamaModelListRequest;
use crate::OllamaPromptTooLong;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaChatFrame;
use cloud_terrastodon_ollama_types::OllamaChatOptions;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaErrorResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::future::Future;
use std::panic::Location;

/// Generate one assistant turn using [POST /api/chat](https://docs.ollama.com/api/chat).
///
/// The daemon must advertise an installed model without a remote backend. The
/// chat stream is invocation-local and can be cancelled without leaving artifacts.
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct OllamaChatRequest {
    pub server: OllamaServerUrl,
    pub model: OllamaModelName,
    pub messages: Vec<OllamaMessage>,
    #[facet(default)]
    pub tools: Vec<OllamaToolDefinition>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub options: Option<OllamaChatOptions>,
}

impl OllamaChatRequest {
    /// Stream decoded increments and return a complete assistant turn.
    /// Callbacks receive increments before they are combined. The caller decides
    /// whether any returned tool calls are admitted.
    #[track_caller]
    pub fn receive<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        mut on_chunk: impl FnMut(&OllamaChatResponse) -> Result<()> + Send + 'a,
    ) -> impl Future<Output = Result<OllamaChatResponse>> + Send + 'a {
        let caller = Location::caller();
        async move {
            ensure!(!self.messages.is_empty(), "Ollama chat requires a message");
            if let Some(options) = &self.options {
                ensure!(
                    options.num_ctx != Some(0),
                    "Ollama options.num_ctx must be greater than zero"
                );
            }
            let options = self.options.filter(|options| !options.is_empty());
            let model = OllamaModelListRequest {
                server: self.server.clone(),
            }
            .resolve_local_model(&self.model, executor)
            .await?;

            let request = RestRequest::from_method_and_url_for_service(
                Method::POST,
                self.server.as_url().join("api/chat")?,
                RestService::Ollama,
            )?
            .cancellation_safe()
            .body(facet_json::to_string(&OllamaChatBody {
                model,
                messages: self.messages,
                stream: true,
                tools: self.tools,
                options,
            })?);
            let mut complete = None;
            let mut message = OllamaMessage::new(OllamaMessageRole::Assistant, "");
            request
                .receive_ndjson_with_http_error::<OllamaChatFrame, OllamaErrorResponse>(
                    executor,
                    8 * 1024 * 1024,
                    16 * 1024,
                    |frame| {
                        let mut frame = match frame {
                            OllamaChatFrame::Error(error) => {
                                if let Some(overflow) =
                                    OllamaPromptTooLong::from_response(&self.model, &error)
                                {
                                    return Err(Report::new(overflow));
                                }
                                bail!("Ollama chat failed: {}", error.message_for_display());
                            }
                            OllamaChatFrame::Response(frame) => *frame,
                        };
                        ensure!(
                            complete.is_none(),
                            "Ollama sent data after completing its turn"
                        );
                        ensure!(
                            frame.message.role == OllamaMessageRole::Assistant,
                            "Ollama returned a message with a non-assistant role"
                        );
                        on_chunk(&frame)?;
                        message.content.push_str(&frame.message.content);
                        if let Some(thinking) = frame.message.thinking.take() {
                            message
                                .thinking
                                .get_or_insert_with(String::new)
                                .push_str(&thinking);
                        }
                        message.tool_calls.append(&mut frame.message.tool_calls);
                        message.images.append(&mut frame.message.images);
                        if frame.done {
                            complete = Some(frame);
                        }
                        Ok(())
                    },
                    |error, source| {
                        if let Some(overflow) =
                            OllamaPromptTooLong::from_response(&self.model, &error)
                        {
                            source.wrap_err(overflow)
                        } else {
                            source.wrap_err(format!(
                                "Ollama chat for {} failed: {}",
                                self.model,
                                error.message_for_display()
                            ))
                        }
                    },
                )
                .await?;
            executor.cancellation().bail_if_cancelled()?;
            let Some(mut complete) = complete else {
                bail!("Ollama stream ended before completing the turn (called from {caller})");
            };
            complete.message = message;
            Ok(complete)
        }
    }
}

impl Operation for OllamaChatRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = OllamaChatResponse;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move { self.receive(&executor, |_| Ok(())).await })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaChatRequest);
cloud_terrastodon_registry::register_operation!(OllamaChatRequest);
