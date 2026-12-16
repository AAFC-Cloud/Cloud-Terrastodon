use super::ChatContextDraftId;
use crate::agent_chat::ChatMessage;
use crate::agent_chat::ChatSnapshot;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use jiff::Timestamp;

/// Detached snapshot of the ordered model context at one chat revision.
///
/// Later chat activity never updates the draft. It records the source revision
/// so a commit can report exactly which context it was prepared from.
#[derive(Clone, Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ChatContextDraft {
    pub id: ChatContextDraftId,
    pub source_chat_id: crate::AgentChatThreadId,
    pub source_revision: u64,
    #[facet(default)]
    pub created_by: Option<CallerPrincipal>,
    #[facet(default)]
    pub last_edited_by: Option<CallerPrincipal>,
    pub revision: u32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub author: ExecutionOrigin,
    pub messages: Vec<ChatMessage>,
}

impl ChatContextDraft {
    pub fn new(caller: CallerPrincipal, snapshot: &ChatSnapshot) -> Self {
        let now = Timestamp::now();
        Self {
            id: ChatContextDraftId::default(),
            source_chat_id: snapshot.status.chat_id,
            source_revision: snapshot.status.revision,
            created_by: Some(caller.clone()),
            last_edited_by: Some(caller.clone()),
            revision: 1,
            created_at: now,
            updated_at: now,
            author: caller.origin(),
            messages: snapshot.messages.clone(),
        }
    }

    /// Replace the draft contents while preserving its identity and source revision.
    pub fn revised(&self, editor: CallerPrincipal, messages: Vec<ChatMessage>) -> Self {
        Self {
            last_edited_by: Some(editor),
            revision: self.revision + 1,
            updated_at: Timestamp::now(),
            messages,
            ..self.clone()
        }
    }

    /// Validate that the draft is a complete context that can replace the active one.
    pub fn validate(&self) -> Result<()> {
        validate_context_messages(&self.messages)
    }
}

/// Draft and live contexts obey the same correspondence and ordering rules.
pub fn validate_context_messages(messages: &[ChatMessage]) -> Result<()> {
    ChatSnapshot::validate_context(messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_chat::ChatMessage;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_ollama_types::OllamaMessage;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;
    use cloud_terrastodon_ollama_types::OllamaToolCall;
    use cloud_terrastodon_ollama_types::OllamaToolCallFunction;

    fn call() -> ChatMessage {
        let mut message = OllamaMessage::new(OllamaMessageRole::Assistant, "");
        message.tool_calls.push(OllamaToolCall {
            id: Some("call-1".into()),
            kind: None,
            function: OllamaToolCallFunction {
                index: 0,
                name: "shell".into(),
                arguments: Default::default(),
            },
        });
        ChatMessage::new(ExecutionOrigin::Agent, message)
    }

    fn reply(id: Option<&str>) -> ChatMessage {
        let mut message = OllamaMessage::new(OllamaMessageRole::Tool, "ok");
        message.tool_name = Some("shell".into());
        message.tool_call_id = id.map(str::to_owned);
        ChatMessage::new(ExecutionOrigin::Agent, message)
    }

    #[test]
    fn a_complete_context_pairs_each_tool_call_with_one_reply() {
        let call = call();
        let reply = reply(Some("call-1"));
        assert!(validate_context_messages(&[call.clone(), reply.clone()]).is_ok());
        assert!(validate_context_messages(&[reply]).is_err());
        assert!(validate_context_messages(&[call]).is_err());
    }
}
