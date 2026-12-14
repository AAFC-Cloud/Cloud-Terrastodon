use crate::OllamaChatRequest;
use crate::OllamaPromptTooLong;
use crate::OllamaToolHandler;
use crate::OllamaToolOutcome;
use crate::ollama_pending_turn::OllamaPendingTurn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaChatOptions;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use std::collections::BTreeSet;

/// An in-memory [Ollama chat](https://docs.ollama.com/api/chat) transcript.
///
/// A transcript contains complete sets of user, assistant and tool messages.
/// Each send owns its pending messages until the final assistant reply arrives.
pub struct OllamaConversation {
    server: OllamaServerUrl,
    model: OllamaModelName,
    system_message: Option<OllamaMessage>,
    pub(crate) messages: Vec<OllamaMessage>,
    last_tools: Vec<OllamaToolDefinition>,
    num_ctx: Option<u64>,
}

impl OllamaConversation {
    /// Start an empty transcript for the chosen model.
    pub fn new(server: OllamaServerUrl, model: OllamaModelName) -> Self {
        Self {
            server,
            model,
            system_message: None,
            messages: Vec::new(),
            last_tools: Vec::new(),
            num_ctx: None,
        }
    }

    /// Set the system message that precedes the transcript on subsequent requests.
    pub fn set_system_prompt(&mut self, prompt: String) {
        self.system_message = Some(OllamaMessage::new(OllamaMessageRole::System, prompt));
    }

    /// Set or clear the requested runner context window (`options.num_ctx`) for subsequent requests.
    pub fn set_num_ctx(&mut self, num_ctx: Option<u64>) {
        self.num_ctx = num_ctx.filter(|&tokens| tokens > 0);
    }

    /// Inspect the currently requested runner context window (`options.num_ctx`).
    pub fn num_ctx(&self) -> Option<u64> {
        self.num_ctx
    }

    /// Clear the transcript while keeping the model.
    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Inspect the messages from completed turns.
    pub fn messages(&self) -> &[OllamaMessage] {
        &self.messages
    }

    /// Snapshot the `/api/chat` request payload representing committed messages so far.
    pub fn snapshot_body(&self) -> OllamaChatBody {
        self.build_body_with_pending(&[])
    }

    pub(crate) fn build_body_with_pending(&self, pending: &[OllamaMessage]) -> OllamaChatBody {
        OllamaChatBody {
            model: self.model.clone(),
            messages: self
                .system_message
                .iter()
                .chain(&self.messages)
                .chain(pending)
                .cloned()
                .collect(),
            stream: true,
            tools: self.last_tools.clone(),
            options: self.num_ctx.map(|num_ctx| OllamaChatOptions {
                num_ctx: Some(num_ctx),
            }),
        }
    }

    pub(crate) fn commit_pending(&mut self, pending: Vec<OllamaMessage>) {
        self.messages.extend(pending);
    }

    /// Stream a turn with an optional caller-provided tool handler.
    /// The transcript is committed once the assistant finishes the whole turn.
    /// If the daemon rejects a prompt after tool execution, try the generation
    /// once more with shorter tool replies, retaining their call identities.
    pub async fn send(
        &mut self,
        user: OllamaMessage,
        executor: &CloudTerrastodonExecutor,
        tools: Option<&dyn OllamaToolHandler>,
        on_chunk: impl FnMut(&OllamaChatResponse) -> Result<()> + Send,
    ) -> Result<OllamaChatResponse> {
        self.send_observing_requests(user, executor, tools, |_| {}, on_chunk)
            .await
    }

    /// Like [`Self::send`], invoking `on_request` with each `/api/chat` payload
    /// right before sending it and again once the completed turn commits.
    pub async fn send_observing_requests(
        &mut self,
        user: OllamaMessage,
        executor: &CloudTerrastodonExecutor,
        tools: Option<&dyn OllamaToolHandler>,
        mut on_request: impl FnMut(&OllamaChatBody) + Send,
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
        let mut advertised = BTreeSet::new();
        for definition in &definitions {
            ensure!(
                advertised.insert(definition.function.name.as_str()),
                "duplicate Ollama tool definition for {}",
                definition.function.name
            );
        }
        self.last_tools = definitions.clone();
        let server = self.server.clone();
        let model = self.model.clone();
        let mut turn = OllamaPendingTurn::new(self, &mut on_request, user);
        let mut retried_with_shorter_results = false;
        let mut sent_unavailable_tool_feedback = false;
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let mut received_frame = false;
            let body = turn.build_request_body();
            turn.notify_request();
            turn.begin_generation();
            let response = OllamaChatRequest {
                server: server.clone(),
                model: model.clone(),
                messages: body.messages,
                tools: body.tools,
                options: body.options,
            }
            .receive(executor, |chunk| {
                received_frame = true;
                if !chunk.message.content.is_empty() {
                    turn.record_streamed_content(&chunk.message.content);
                }
                on_chunk(chunk)
            })
            .await;
            let response = match response {
                Err(error)
                    if !received_frame
                        && !retried_with_shorter_results
                        && error.downcast_ref::<OllamaPromptTooLong>().is_some()
                        && turn.shorten_tool_results() =>
                {
                    // Retry the rejected generation. The assistant call and
                    // tool messages are already present, so nothing runs again.
                    retried_with_shorter_results = true;
                    continue;
                }
                response => response?,
            };
            executor.cancellation().bail_if_cancelled()?;
            ensure!(
                response.done && response.message.role == OllamaMessageRole::Assistant,
                "Ollama did not return a complete assistant message"
            );
            if response.message.tool_calls.is_empty() {
                ensure_non_empty_final_reply(&response)?;
                turn.commit_final(response.message.clone());
                return Ok(response);
            }
            let Some(tools) = tools.filter(|_| !advertised.is_empty()) else {
                bail!("Ollama requested tools for a tool-free conversation");
            };
            ensure!(
                response.done_reason.as_deref() != Some("length"),
                "Ollama reached the response limit before completing its tool calls"
            );
            let context = tools.context();
            if let Some(context) = context {
                turn.expose_context(context)?;
            }
            let (calls, replies) = turn.begin_tool_batch(response.message);
            let outcome = respond_to_tool_calls_into(
                calls,
                &advertised,
                tools,
                executor,
                &mut sent_unavailable_tool_feedback,
                replies,
            )
            .await;
            match outcome {
                Err(error) => {
                    turn.fail_tool_batch(&error.to_string());
                    return Err(error);
                }
                Ok(status) => {
                    if let Some(context) = context {
                        turn.edit_context(context, status)?;
                    }
                    turn.finish_tool_batch();
                }
            }
        }
    }

    pub(crate) fn shorten_tool_results(pending: &mut [OllamaMessage]) -> bool {
        const TOO_LARGE: &str = "Tool result exceeded the model's context window. Request a smaller result or explain the limitation.";
        let mut shortened = false;
        for message in pending {
            if message.role == OllamaMessageRole::Tool && message.content.len() > TOO_LARGE.len() {
                message.content = TOO_LARGE.to_owned();
                shortened = true;
            }
        }
        shortened
    }
}

fn ensure_non_empty_final_reply(response: &OllamaChatResponse) -> Result<()> {
    if !response.message.content.trim().is_empty() {
        return Ok(());
    }
    let reason = response.done_reason.as_deref().unwrap_or("unknown");
    let thinking_chars = response
        .message
        .thinking
        .as_deref()
        .map(str::trim)
        .filter(|thinking| !thinking.is_empty())
        .map(|thinking| thinking.chars().count());
    match thinking_chars {
        Some(chars) => {
            bail!(
                "Ollama returned no visible reply after {chars} thinking characters (done_reason: {reason})"
            );
        }
        None => {
            bail!(
                "Ollama returned an empty assistant reply without tool calls (done_reason: {reason})"
            );
        }
    }
}

#[cfg(test)]
async fn respond_to_tool_calls(
    calls: &[OllamaToolCall],
    advertised: &BTreeSet<&str>,
    tools: &dyn OllamaToolHandler,
    executor: &CloudTerrastodonExecutor,
    sent_unavailable_tool_feedback: &mut bool,
) -> Result<Vec<OllamaMessage>> {
    let mut results = Vec::with_capacity(calls.len());
    respond_to_tool_calls_into(
        calls,
        advertised,
        tools,
        executor,
        sent_unavailable_tool_feedback,
        &mut results,
    )
    .await?;
    Ok(results)
}

async fn respond_to_tool_calls_into(
    calls: &[OllamaToolCall],
    advertised: &BTreeSet<&str>,
    tools: &dyn OllamaToolHandler,
    executor: &CloudTerrastodonExecutor,
    sent_unavailable_tool_feedback: &mut bool,
    results: &mut Vec<OllamaMessage>,
) -> Result<OllamaToolOutcome> {
    // Check the complete batch before allowing any of its calls to run.
    let unavailable = calls
        .iter()
        .map(|call| call.function.name.as_str())
        .find(|name| !advertised.contains(name));
    let rejection = if let Some(name) = unavailable {
        ensure!(
            !*sent_unavailable_tool_feedback,
            "Ollama requested unavailable tool {name:?} after receiving a correction"
        );
        let names = advertised.iter().copied().collect::<Vec<_>>().join(", ");
        Some(format!(
            "No calls in this batch ran because a requested function was unavailable. Retry with an advertised function name ({names}) and put its inputs in the arguments object."
        ))
    } else {
        None
    };
    // Allow a correction without looping if the model repeats the mistake.
    *sent_unavailable_tool_feedback = rejection.is_some();
    let mut outcomes = Vec::with_capacity(calls.len());
    for call in calls {
        let mut outcome = OllamaToolOutcome::Keep;
        let content = match &rejection {
            Some(message) => message.clone(),
            None => {
                executor
                    .cancellable_scope(async |child| {
                        tools.invoke_classified(call, &child, &mut outcome).await
                    })
                    .await?
            }
        };
        executor.cancellation().bail_if_cancelled()?;
        let mut message = OllamaMessage::new(OllamaMessageRole::Tool, content);
        message.tool_name = Some(call.function.name.clone());
        message.tool_call_id = call.id.clone();
        outcomes.push(outcome);
        results.push(message);
    }
    // Never split an assistant batch from its tool responses.
    Ok(
        if !outcomes.is_empty() && outcomes.iter().all(|o| *o == OllamaToolOutcome::Invalid) {
            OllamaToolOutcome::Invalid
        } else if outcomes.contains(&OllamaToolOutcome::Succeeded) {
            OllamaToolOutcome::Succeeded
        } else {
            OllamaToolOutcome::Keep
        },
    )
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

    fn call(name: &str, id: &str) -> OllamaToolCall {
        OllamaToolCall {
            id: Some(id.to_owned()),
            function: OllamaToolCallFunction {
                index: 0,
                name: name.to_owned(),
                arguments: Default::default(),
            },
            kind: Some(OllamaToolKind::Function),
        }
    }

    #[test]
    fn shortening_results_preserves_the_pending_turn_and_tool_call_ids() -> Result<()> {
        let user = OllamaMessage::new(OllamaMessageRole::User, "Show the first few rows");
        let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "Checking the rows");
        assistant.tool_calls = vec![call("list", "long"), call("list", "short")];
        let mut long = OllamaMessage::new(OllamaMessageRole::Tool, "many rows\n".repeat(200));
        long.tool_name = Some("list".to_owned());
        long.tool_call_id = Some("long".to_owned());
        let mut short = OllamaMessage::new(OllamaMessageRole::Tool, "[]");
        short.tool_name = long.tool_name.clone();
        short.tool_call_id = Some("short".to_owned());
        let original = [user, assistant, long, short];
        let mut pending = original.clone();

        assert!(OllamaConversation::shorten_tool_results(&mut pending));
        assert_eq!(&pending[..2], &original[..2]);
        assert_eq!(pending[3], original[3]);
        assert!(pending[2].content.contains("context window"));
        pending[2].content.clone_from(&original[2].content);
        assert_eq!(pending, original);
        Ok(())
    }

    #[tokio::test]
    async fn corrects_unavailable_tool_calls_without_running_the_batch() -> Result<()> {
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
                let calls = [
                    call("shell_execute", "call-first"),
                    call("second", "call-second"),
                ];
                let advertised = BTreeSet::from(["shell_execute", "second"]);
                let mut corrected = false;

                let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
                assistant.tool_calls = vec![
                    calls[0].clone(),
                    call("tool-result show", "call-unavailable"),
                ];
                let wire = facet_json::to_string(&assistant)?;
                let assistant: OllamaMessage = facet_json::from_str(&wire)?;
                let rejected = &assistant.tool_calls;
                let replies =
                    respond_to_tool_calls(rejected, &advertised, &tools, &executor, &mut corrected)
                        .await?;
                assert_eq!(tools.0.load(Ordering::Relaxed), 0);
                assert_eq!(replies.len(), rejected.len());
                for (reply, call) in replies.iter().zip(rejected) {
                    assert_eq!(reply.role, OllamaMessageRole::Tool);
                    assert_eq!(reply.tool_name.as_ref(), Some(&call.function.name));
                    assert_eq!(reply.tool_call_id, call.id);
                    assert!(reply.content.contains("No calls in this batch ran"));
                    assert!(reply.content.contains("shell_execute"));
                }
                let repeated =
                    respond_to_tool_calls(rejected, &advertised, &tools, &executor, &mut corrected)
                        .await
                        .unwrap_err();
                assert!(
                    repeated
                        .to_string()
                        .contains("after receiving a correction")
                );
                assert_eq!(tools.0.load(Ordering::Relaxed), 0);

                let replies =
                    respond_to_tool_calls(&calls, &advertised, &tools, &executor, &mut corrected)
                        .await?;
                assert!(!corrected);
                assert_eq!(replies.len(), calls.len());
                for (reply, call) in replies.iter().zip(&calls) {
                    assert_eq!(reply.role, OllamaMessageRole::Tool);
                    assert_eq!(reply.tool_name.as_ref(), Some(&call.function.name));
                    assert_eq!(reply.tool_call_id, call.id);
                    assert_eq!(reply.content, call.function.name.as_str());
                }

                cancel.request_cancel("test cancelled tool invocation");
                let error =
                    respond_to_tool_calls(&calls, &advertised, &tools, &executor, &mut corrected)
                        .await
                        .unwrap_err();
                assert!(error.downcast_ref::<CancellationError>().is_some());
                assert_eq!(tools.0.load(Ordering::Relaxed), calls.len());
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn snapshot_body_includes_system_prompt_and_model() -> Result<()> {
        let mut conversation =
            OllamaConversation::new(OllamaServerUrl::local()?, "test:latest".parse()?);
        conversation.set_system_prompt("Be concise.".to_owned());
        let body = conversation.snapshot_body();
        assert_eq!(body.model.as_str(), "test:latest");
        assert!(body.stream);
        assert_eq!(body.messages.len(), 1);
        assert_eq!(body.messages[0].role, OllamaMessageRole::System);
        assert_eq!(body.messages[0].content, "Be concise.");
        assert_eq!(body.options, None);

        conversation.set_num_ctx(Some(131_072));
        assert_eq!(conversation.num_ctx(), Some(131_072));
        assert_eq!(
            conversation.snapshot_body().options,
            Some(OllamaChatOptions {
                num_ctx: Some(131_072),
            })
        );
        conversation.set_num_ctx(Some(0));
        assert_eq!(conversation.num_ctx(), None);
        assert_eq!(conversation.snapshot_body().options, None);
        Ok(())
    }

    #[test]
    fn pending_turn_requires_explicit_pruning_and_preserves_complete_exchanges() -> Result<()> {
        let mut conversation =
            OllamaConversation::new(OllamaServerUrl::local()?, "test:latest".parse()?);
        let mut notify = |_: &OllamaChatBody| {};
        let mut turn = OllamaPendingTurn::new(
            &mut conversation,
            &mut notify,
            OllamaMessage::new(OllamaMessageRole::User, "question"),
        );
        let context = crate::OllamaContext::default();
        for (id, outcome) in [
            ("bad", OllamaToolOutcome::Invalid),
            ("other", OllamaToolOutcome::Keep),
            ("ok", OllamaToolOutcome::Succeeded),
        ] {
            turn.expose_context(&context)?;
            let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
            assistant.tool_calls = vec![call("shell_execute", id)];
            let (_, replies) = turn.begin_tool_batch(assistant);
            let mut reply = OllamaMessage::new(OllamaMessageRole::Tool, id);
            reply.tool_call_id = Some(id.into());
            replies.push(reply);
            turn.edit_context(&context, outcome)?;
            turn.finish_tool_batch();
        }
        assert_eq!(turn.build_request_body().messages.len(), 7);
        turn.expose_context(&context)?;
        assert!(context.show(1)?.contains("failed preparation"));
        assert!(context.remove(0).is_err());
        assert!(context.remove(2).is_err());
        assert!(context.show(1)?.contains("bad"));
        context.remove(1)?;
        assert!(context.remove(1).is_err());
        context.add("identity found".into())?;
        turn.edit_context(&context, OllamaToolOutcome::Keep)?;
        turn.expose_context(&context)?;
        assert!(context.show(1).is_err());
        assert!(context.show(3)?.contains("other"));
        let body = turn.build_request_body();
        assert_eq!(body.messages[5].content, "[Working note] identity found");
        assert_eq!(body.messages[2].content, "other");
        assert_eq!(body.messages[4].content, "ok");
        Ok(())
    }

    #[test]
    fn pending_turn_preserves_interrupted_tool_and_streamed_progress_but_rolls_back_unstarted_turns()
    -> Result<()> {
        let mut conversation =
            OllamaConversation::new(OllamaServerUrl::local()?, "test:latest".parse()?);
        conversation.set_system_prompt("System".to_owned());
        let mut snapshots = Vec::new();

        // 1. An untouched turn (e.g. connection refused before any frame) rolls back cleanly.
        {
            let mut on_request = |body: &OllamaChatBody| snapshots.push(body.clone());
            let _turn = OllamaPendingTurn::new(
                &mut conversation,
                &mut on_request,
                OllamaMessage::new(OllamaMessageRole::User, "Never reached model"),
            );
        }
        assert!(conversation.messages().is_empty());
        assert!(snapshots.is_empty());

        // 2. Stopping mid-tool-batch keeps prior rounds AND balances the interrupted batch.
        {
            let mut on_request = |body: &OllamaChatBody| snapshots.push(body.clone());
            let mut turn = OllamaPendingTurn::new(
                &mut conversation,
                &mut on_request,
                OllamaMessage::new(OllamaMessageRole::User, "Check user entitlement"),
            );
            let mut first_assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
            first_assistant.tool_calls = vec![call("shell_execute", "call-1")];
            let (_, replies) = turn.begin_tool_batch(first_assistant);
            let mut reply = OllamaMessage::new(OllamaMessageRole::Tool, "account info");
            reply.tool_name = Some("shell_execute".to_owned());
            reply.tool_call_id = Some("call-1".to_owned());
            replies.push(reply);
            turn.finish_tool_batch();

            let mut second_assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
            second_assistant.tool_calls = vec![
                call("shell_execute", "call-2"),
                call("shell_execute", "call-3"),
            ];
            let _ = turn.begin_tool_batch(second_assistant);
            turn.fail_tool_batch("Reply stopped after denial: use show instead");
        }
        assert_eq!(conversation.messages().len(), 7);
        assert_eq!(conversation.messages()[0].content, "Check user entitlement");
        assert_eq!(conversation.messages()[2].content, "account info");
        assert_eq!(conversation.messages()[4].role, OllamaMessageRole::Tool);
        assert_eq!(
            conversation.messages()[4].content,
            "Reply stopped after denial: use show instead"
        );
        assert_eq!(
            conversation.messages()[4].tool_call_id.as_deref(),
            Some("call-2")
        );
        assert_eq!(
            conversation.messages()[5].content,
            "Skipped because the turn stopped."
        );
        assert_eq!(
            conversation.messages()[5].tool_call_id.as_deref(),
            Some("call-3")
        );
        assert_eq!(
            conversation.messages()[6].role,
            OllamaMessageRole::Assistant
        );
        assert_eq!(
            conversation.messages()[6].content,
            "Stopped before finishing the reply."
        );
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].messages.len(), 8);

        // 3. Dropping mid-stream preserves the user prompt and streamed partial reply.
        {
            let mut on_request = |body: &OllamaChatBody| snapshots.push(body.clone());
            let mut turn = OllamaPendingTurn::new(
                &mut conversation,
                &mut on_request,
                OllamaMessage::new(OllamaMessageRole::User, "What were we doing?"),
            );
            turn.record_streamed_content("We were checking ");
            turn.record_streamed_content("the entitlement");
        }
        assert_eq!(conversation.messages().len(), 9);
        assert_eq!(conversation.messages()[7].content, "What were we doing?");
        assert_eq!(
            conversation.messages()[8].content,
            "We were checking the entitlement"
        );

        // 4. Dropping after a completed tool batch while thinking (before any streamed text)
        // also closes with an assistant message so the next user prompt never follows `tool`.
        {
            let mut on_request = |body: &OllamaChatBody| snapshots.push(body.clone());
            let mut turn = OllamaPendingTurn::new(
                &mut conversation,
                &mut on_request,
                OllamaMessage::new(OllamaMessageRole::User, "Fetch teams"),
            );
            let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
            assistant.tool_calls = vec![call("shell_execute", "call-4")];
            let (_, replies) = turn.begin_tool_batch(assistant);
            let mut reply = OllamaMessage::new(OllamaMessageRole::Tool, "[]");
            reply.tool_name = Some("shell_execute".to_owned());
            reply.tool_call_id = Some("call-4".to_owned());
            replies.push(reply);
            turn.finish_tool_batch();
        }
        assert_eq!(conversation.messages().len(), 13);
        assert_eq!(conversation.messages()[11].role, OllamaMessageRole::Tool);
        assert_eq!(
            conversation.messages()[12].role,
            OllamaMessageRole::Assistant
        );
        assert_eq!(
            conversation.messages()[12].content,
            "Stopped before finishing the reply."
        );
        Ok(())
    }

    #[test]
    fn rejects_empty_and_thinking_only_final_replies() -> Result<()> {
        let mut response: OllamaChatResponse = facet_json::from_str(
            r#"{
                "model": "test:latest",
                "created_at": "2026-12-12T00:00:00Z",
                "message": { "role": "assistant", "content": "" },
                "done": true,
                "done_reason": "stop"
            }"#,
        )?;
        let empty_error = ensure_non_empty_final_reply(&response)
            .unwrap_err()
            .to_string();
        assert!(empty_error.contains("empty assistant reply"));
        assert!(empty_error.contains("done_reason: stop"));

        response.message.thinking = Some("considering next step".to_owned());
        response.done_reason = Some("length".to_owned());
        let thinking_error = ensure_non_empty_final_reply(&response)
            .unwrap_err()
            .to_string();
        assert!(thinking_error.contains("21 thinking characters"));
        assert!(thinking_error.contains("done_reason: length"));

        response.message.content = "Done.".to_owned();
        ensure_non_empty_final_reply(&response)?;
        Ok(())
    }
}
