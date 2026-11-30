use crate::OllamaChatRequest;
use crate::ollama_demo_tool::OllamaDemoTool;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eyre::Result;
use eyre::ensure;

/// An in-memory [Ollama chat](https://docs.ollama.com/api/chat) transcript.
///
/// A transcript contains complete sets of user, assistant and tool messages.
/// Each send owns its pending messages until the final assistant reply arrives.
pub struct OllamaConversation {
    server: OllamaServerUrl,
    model: OllamaModelName,
    messages: Vec<OllamaMessage>,
    demo_tools: bool,
}

impl OllamaConversation {
    // Bounds on local orchestration, independent of model and server limits.
    const MAX_TOOL_ROUNDS: usize = 8;
    const MAX_CALLS_PER_ROUND: usize = 16;

    /// Start an empty transcript under the chosen model and tool policy.
    pub fn new(server: OllamaServerUrl, model: OllamaModelName, demo_tools: bool) -> Self {
        Self {
            server,
            model,
            messages: Vec::new(),
            demo_tools,
        }
    }

    /// Clear the transcript while keeping the model and tool policy.
    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Inspect the messages from completed turns.
    pub fn messages(&self) -> &[OllamaMessage] {
        &self.messages
    }

    /// Stream a user turn, resolve admitted tool calls, and commit the full turn.
    pub async fn send(
        &mut self,
        user: OllamaMessage,
        executor: &CloudTerrastodonExecutor,
        mut on_chunk: impl FnMut(&OllamaChatResponse) -> Result<()> + Send,
    ) -> Result<OllamaChatResponse> {
        ensure!(
            user.role == OllamaMessageRole::User,
            "expected a user message"
        );
        let tools = if self.demo_tools {
            OllamaDemoTool::ALL
                .into_iter()
                .map(OllamaDemoTool::definition)
                .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let mut pending = vec![user];
        let mut tool_rounds = 0;
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let response = OllamaChatRequest {
                server: self.server.clone(),
                model: self.model.clone(),
                messages: self.messages.iter().chain(&pending).cloned().collect(),
                tools: tools.clone(),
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
            ensure!(
                self.demo_tools,
                "Ollama requested tools for a tool-free conversation"
            );
            ensure!(
                response.done_reason.as_deref() != Some("length"),
                "Ollama reached the response limit before completing its tool calls"
            );
            ensure!(
                tool_rounds < Self::MAX_TOOL_ROUNDS && calls.len() <= Self::MAX_CALLS_PER_ROUND,
                "Ollama exceeded the conversation's tool call limit"
            );
            let admitted = calls
                .iter()
                .map(|call| OllamaDemoTool::find(&call.function.name))
                .collect::<Result<Vec<_>>>()?;
            let mut results = Vec::with_capacity(calls.len());
            for (call, tool) in calls.iter().zip(admitted) {
                executor.cancellation().bail_if_cancelled()?;
                results.push(tool.invoke(call, executor).await?);
            }
            pending.push(response.message);
            pending.extend(results);
            tool_rounds += 1;
        }
    }
}
