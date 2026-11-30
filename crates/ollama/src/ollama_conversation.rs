use crate::OllamaChatRequest;
use crate::OllamaToolHandler;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolName;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use std::collections::HashSet;

/// An in-memory [Ollama chat](https://docs.ollama.com/api/chat) transcript.
///
/// A transcript contains complete sets of user, assistant and tool messages.
/// Each send owns its pending messages until the final assistant reply arrives.
pub struct OllamaConversation {
    server: OllamaServerUrl,
    model: OllamaModelName,
    messages: Vec<OllamaMessage>,
}

impl OllamaConversation {
    // Bounds on local orchestration, independent of model and server limits.
    const MAX_TOOL_ROUNDS: usize = 8;
    const MAX_CALLS_PER_ROUND: usize = 16;

    /// Start an empty transcript for the chosen model.
    pub fn new(server: OllamaServerUrl, model: OllamaModelName) -> Self {
        Self {
            server,
            model,
            messages: Vec::new(),
        }
    }

    /// Clear the transcript while keeping the model.
    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Inspect the messages from completed turns.
    pub fn messages(&self) -> &[OllamaMessage] {
        &self.messages
    }

    /// Stream a turn with an optional caller-provided tool handler.
    /// The transcript is committed once the assistant finishes the whole turn.
    pub async fn send(
        &mut self,
        user: OllamaMessage,
        executor: &CloudTerrastodonExecutor,
        tools: Option<&dyn OllamaToolHandler>,
        mut on_chunk: impl FnMut(&OllamaChatResponse) -> Result<()> + Send,
    ) -> Result<OllamaChatResponse> {
        ensure!(
            user.role == OllamaMessageRole::User,
            "expected a user message"
        );
        let definitions = tools
            .map(OllamaToolHandler::definitions)
            .transpose()?
            .unwrap_or_default();
        let mut advertised = HashSet::with_capacity(definitions.len());
        for definition in &definitions {
            ensure!(
                advertised.insert(&definition.function.name),
                "duplicate Ollama tool definition for {}",
                definition.function.name
            );
        }
        let mut pending = vec![user];
        let mut tool_rounds = 0;
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let response = OllamaChatRequest {
                server: self.server.clone(),
                model: self.model.clone(),
                messages: self.messages.iter().chain(&pending).cloned().collect(),
                tools: definitions.clone(),
            }
            .receive(executor, &mut on_chunk)
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            ensure!(
                response.done && response.message.role == OllamaMessageRole::Assistant,
                "Ollama did not return a complete assistant message"
            );
            let calls = &response.message.tool_calls;
            if calls.is_empty() {
                self.messages.extend(pending);
                self.messages.push(response.message.clone());
                return Ok(response);
            }
            let Some(tools) = tools.filter(|_| !advertised.is_empty()) else {
                bail!("Ollama requested tools for a tool-free conversation");
            };
            ensure!(
                response.done_reason.as_deref() != Some("length"),
                "Ollama reached the response limit before completing its tool calls"
            );
            ensure!(
                tool_rounds < Self::MAX_TOOL_ROUNDS && calls.len() <= Self::MAX_CALLS_PER_ROUND,
                "Ollama exceeded the conversation's tool call limit"
            );
            let results = invoke_tool_calls(calls, &advertised, tools, executor).await?;
            pending.push(response.message);
            pending.extend(results);
            tool_rounds += 1;
        }
    }
}

async fn invoke_tool_calls(
    calls: &[OllamaToolCall],
    advertised: &HashSet<&OllamaToolName>,
    tools: &dyn OllamaToolHandler,
    executor: &CloudTerrastodonExecutor,
) -> Result<Vec<OllamaMessage>> {
    // Check the complete batch before allowing any of its calls to run.
    for call in calls {
        ensure!(
            advertised.contains(&call.function.name),
            "Ollama requested an unavailable tool {}",
            call.function.name
        );
    }
    let mut results = Vec::with_capacity(calls.len());
    for call in calls {
        let content = executor
            .cancellable_scope(async |child| tools.invoke(call, &child).await)
            .await?;
        executor.cancellation().bail_if_cancelled()?;
        let mut message = OllamaMessage::new(OllamaMessageRole::Tool, content);
        message.tool_name = Some(call.function.name.clone());
        message.tool_call_id = call.id.clone();
        results.push(message);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionFuture;
    use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
    use cloud_terrastodon_ollama_types::OllamaToolDefinition;
    use cloud_terrastodon_ollama_types::OllamaToolKind;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;
    use teamy_cancellation::CancellationError;
    use teamy_cancellation::CancellationToken;

    #[derive(Default)]
    struct RecordingToolHandler(AtomicUsize);

    impl OllamaToolHandler for RecordingToolHandler {
        fn definitions(&self) -> Result<Vec<OllamaToolDefinition>> {
            Ok(Vec::new())
        }

        fn invoke<'a>(
            &'a self,
            call: &'a OllamaToolCall,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> ExecutionFuture<'a, String> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(call.function.name.to_string())
            })
        }
    }

    fn call(name: &str, id: &str) -> Result<OllamaToolCall> {
        Ok(OllamaToolCall {
            id: Some(id.to_owned()),
            function: OllamaToolCallFunction {
                index: 0,
                name: name.parse()?,
                arguments: Default::default(),
            },
            kind: Some(OllamaToolKind::Function),
        })
    }

    #[tokio::test]
    async fn invokes_admitted_tools_and_preserves_the_call_identity() -> Result<()> {
        let cancellation = CancellationToken::new();
        let cancel = cancellation.clone();
        cancellation
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tools = RecordingToolHandler::default();
                let calls = [call("first", "call-first")?, call("second", "call-second")?];
                let advertised = calls.iter().map(|call| &call.function.name).collect();

                let rejected = [calls[0].clone(), call("unregistered", "call-unknown")?];
                let error = invoke_tool_calls(&rejected, &advertised, &tools, &executor)
                    .await
                    .unwrap_err();
                assert!(error.to_string().contains("unavailable tool unregistered"));
                assert_eq!(tools.0.load(Ordering::Relaxed), 0);

                let replies = invoke_tool_calls(&calls, &advertised, &tools, &executor).await?;
                assert_eq!(replies.len(), calls.len());
                for (reply, call) in replies.iter().zip(&calls) {
                    assert_eq!(reply.role, OllamaMessageRole::Tool);
                    assert_eq!(reply.tool_name.as_ref(), Some(&call.function.name));
                    assert_eq!(reply.tool_call_id, call.id);
                    assert_eq!(reply.content, call.function.name.as_str());
                }

                cancel.request_cancel("test cancelled tool invocation");
                let error = invoke_tool_calls(&calls, &advertised, &tools, &executor)
                    .await
                    .unwrap_err();
                assert!(error.downcast_ref::<CancellationError>().is_some());
                assert_eq!(tools.0.load(Ordering::Relaxed), calls.len());
                eyre::Ok(())
            })
            .await
    }
}
