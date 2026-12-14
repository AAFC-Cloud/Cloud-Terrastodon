use crate::OllamaConversation;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaToolCall;

/// Tracks one in-flight `/api/chat` turn and commits completed progress to the
/// owning [`OllamaConversation`] even if the turn stops, errors, or is dropped
/// mid-stream or mid-tool-batch.
pub(crate) struct OllamaPendingTurn<'a, F>
where
    F: FnMut(&OllamaChatBody),
{
    conversation: &'a mut OllamaConversation,
    on_request: &'a mut F,
    pending: Vec<OllamaMessage>,
    streamed_assistant: String,
    in_flight_tool_batch: Option<(OllamaMessage, Vec<OllamaMessage>)>,
    invalid_batches: Vec<std::ops::Range<usize>>,
    committed: bool,
}

impl<'a, F> OllamaPendingTurn<'a, F>
where
    F: FnMut(&OllamaChatBody),
{
    pub(crate) fn new(
        conversation: &'a mut OllamaConversation,
        on_request: &'a mut F,
        user: OllamaMessage,
    ) -> Self {
        Self {
            conversation,
            on_request,
            pending: vec![user],
            streamed_assistant: String::new(),
            in_flight_tool_batch: None,
            invalid_batches: Vec::new(),
            committed: false,
        }
    }

    pub(crate) fn build_request_body(&self) -> OllamaChatBody {
        self.conversation.build_body_with_pending(&self.pending)
    }

    pub(crate) fn notify_request(&mut self) {
        let body = self.build_request_body();
        (self.on_request)(&body);
    }

    pub(crate) fn begin_generation(&mut self) {
        self.streamed_assistant.clear();
    }

    pub(crate) fn record_streamed_content(&mut self, delta: &str) {
        self.streamed_assistant.push_str(delta);
    }

    pub(crate) fn shorten_tool_results(&mut self) -> bool {
        OllamaConversation::shorten_tool_results(&mut self.pending)
    }

    pub(crate) fn begin_tool_batch(
        &mut self,
        assistant: OllamaMessage,
    ) -> (&[OllamaToolCall], &mut Vec<OllamaMessage>) {
        self.streamed_assistant.clear();
        let capacity = assistant.tool_calls.len();
        let (assistant, replies) = self
            .in_flight_tool_batch
            .insert((assistant, Vec::with_capacity(capacity)));
        (&assistant.tool_calls, replies)
    }

    pub(crate) fn finish_tool_batch(&mut self, outcome: crate::OllamaToolOutcome) {
        if let Some((assistant, replies)) = self.in_flight_tool_batch.take() {
            match outcome {
                crate::OllamaToolOutcome::Invalid => {
                    let start = self.pending.len();
                    self.invalid_batches.push(start..start + 1 + replies.len());
                }
                crate::OllamaToolOutcome::Succeeded => {
                    for range in self.invalid_batches.drain(..).rev() {
                        self.pending.drain(range);
                    }
                }
                crate::OllamaToolOutcome::Keep => {}
            }
            self.pending.push(assistant);
            self.pending.extend(replies);
        }
    }

    /// Balance an interrupted tool batch so every assistant `tool_call` receives
    /// a matching `role: "tool"` reply before the turn commits.
    pub(crate) fn fail_tool_batch(&mut self, stop_message: &str) {
        let Some((assistant, mut replies)) = self.in_flight_tool_batch.take() else {
            return;
        };
        let remaining = assistant
            .tool_calls
            .get(replies.len()..)
            .unwrap_or_default();
        for (offset, call) in remaining.iter().enumerate() {
            let content = if offset == 0 {
                stop_message.to_owned()
            } else {
                "Skipped because the turn stopped.".to_owned()
            };
            let mut reply = OllamaMessage::new(OllamaMessageRole::Tool, content);
            reply.tool_name = Some(call.function.name.clone());
            reply.tool_call_id = call.id.clone();
            replies.push(reply);
        }
        self.pending.push(assistant);
        self.pending.extend(replies);
    }

    pub(crate) fn commit_final(mut self, response: OllamaMessage) {
        self.streamed_assistant.clear();
        self.in_flight_tool_batch = None;
        self.pending.push(response);
        self.conversation
            .commit_pending(std::mem::take(&mut self.pending));
        self.committed = true;
        let snapshot = self.conversation.snapshot_body();
        (self.on_request)(&snapshot);
    }
}

impl<F> Drop for OllamaPendingTurn<'_, F>
where
    F: FnMut(&OllamaChatBody),
{
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        if self.in_flight_tool_batch.is_some() {
            self.fail_tool_batch("Tool execution interrupted by user.");
        } else if !self.streamed_assistant.is_empty() {
            self.pending.push(OllamaMessage::new(
                OllamaMessageRole::Assistant,
                std::mem::take(&mut self.streamed_assistant),
            ));
        }
        // Only retain interrupted turns once progress happened (at least one
        // tool exchange or streamed reply); untouched failed requests roll back.
        if self.pending.len() > 1 {
            if self
                .pending
                .last()
                .is_some_and(|message| message.role != OllamaMessageRole::Assistant)
            {
                // Close any tool-terminated interrupted turn with an assistant
                // message so the next user turn never follows `role: "tool"`
                // directly, which breaks chat templates and yields empty replies.
                self.pending.push(OllamaMessage::new(
                    OllamaMessageRole::Assistant,
                    "Stopped before finishing the reply.",
                ));
            }
            self.conversation
                .commit_pending(std::mem::take(&mut self.pending));
            let snapshot = self.conversation.snapshot_body();
            (self.on_request)(&snapshot);
        }
    }
}
