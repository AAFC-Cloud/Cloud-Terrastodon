use super::*;
use crate::AgentChatThreadId;
use crate::ShellShapeType;
use crate::ShellToolResults;
use cloud_terrastodon_ollama_types::OllamaMessageRole as Role;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use eyre::Result;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write;
use teamy_cancellation::CancellationScope;

/// Index only complete, unchanged exchanges in the selected context. A rewrite
/// may reuse a message ID, change a proposal, or remove an entire batch.
#[derive(Default)]
pub struct ChatTranscript {
    replies: HashMap<ChatMessageId, usize>,
    commands: HashMap<(ChatMessageId, usize), usize>,
}

impl ChatTranscript {
    pub fn new(chat: &ChatSnapshot) -> Self {
        let by_reply: HashMap<_, _> = chat
            .calls
            .iter()
            .enumerate()
            .filter_map(|(i, c)| Some((c.model_reply.as_ref()?.id, i)))
            .collect();
        let mut index = Self::default();
        for (pos, m) in chat.messages.iter().enumerate() {
            for (offset, proposal) in m.message.tool_calls.iter().enumerate() {
                if let Some(reply) = chat.messages.get(pos + 1 + offset)
                    && let Some(&i) = by_reply.get(&reply.id)
                    && chat.calls[i].proposal == *proposal
                    && chat.calls[i]
                        .model_reply
                        .as_ref()
                        .is_some_and(|r| r.message == reply.message)
                {
                    index.replies.insert(reply.id, i);
                    index.commands.insert((m.id, offset), i);
                }
            }
        }
        index
    }
    pub fn reply(&self, id: ChatMessageId) -> Option<usize> {
        self.replies.get(&id).copied()
    }
    pub fn command(&self, id: ChatMessageId, offset: usize) -> Option<usize> {
        self.commands.get(&(id, offset)).copied()
    }
    pub fn expression(call: &OllamaToolCall) -> String {
        call.function
            .arguments
            .get("command")
            .and_then(|v| facet_json::from_str::<String>(v.as_ref()).ok())
            .unwrap_or_else(|| facet_json::to_string(call).unwrap_or_default())
    }
}

impl ChatToolCall {
    pub fn local_text(&self) -> Option<&str> {
        match &self.outcome {
            ChatOutcome::Succeeded(s) | ChatOutcome::Failed(s) | ChatOutcome::Rejected(s) => {
                Some(s)
            }
            _ => None,
        }
    }
}
impl ChatSnapshot {
    pub fn transcript(
        &self,
        mode: ChatTranscriptMode,
        selected: Option<&HashSet<ChatMessageId>>,
        session: Option<&ShellToolResults>,
        scope: &CancellationScope,
    ) -> Result<String> {
        use ChatTranscriptMode as Mode;
        let index = ChatTranscript::new(self);
        let mut sections = Vec::new();
        for entry in &self.messages {
            scope.bail_if_cancelled()?;
            if selected.is_some_and(|ids| !ids.contains(&entry.id)) {
                continue;
            }
            let msg = &entry.message;
            if msg.role == Role::Tool {
                if mode == Mode::Messages {
                    continue;
                }
                let call = index.reply(entry.id).map(|i| &self.calls[i]);
                let mut section = String::from("## Tool\n\n");
                match mode {
                    Mode::Local => section.push_str(
                        call.and_then(ChatToolCall::local_text)
                            .unwrap_or(&msg.content),
                    ),
                    Mode::Summaries => {
                        if let Some(call) = call {
                            write!(
                                section,
                                "{} · execution {:?} · disclosure {:?} · {} bytes in context",
                                call.id,
                                call.execution,
                                call.disclosure,
                                msg.content.len()
                            )?;
                        } else {
                            section.push_str("No matching local call");
                        }
                    }
                    Mode::Shapes => {
                        if let (Some(session), Some(call)) = (session, call)
                            && let Some((_, value)) = session.for_call(call.id)?
                            && let Some(peek) = value.peek_facet()
                        {
                            section.push_str(&facet_json::to_string_pretty(
                                &ShellShapeType::describe(peek.shape(), 3, scope)?,
                            )?);
                        } else {
                            section.push_str("Shape unavailable in this session.");
                        }
                    }
                    _ => section.push_str(&msg.content),
                }
                sections.push(section);
                continue;
            }
            if !msg.content.is_empty() || !msg.images.is_empty() {
                let label = match msg.role {
                    Role::User => "You",
                    Role::Assistant => "Assistant",
                    _ => "System",
                };
                let mut section = format!("## {label}\n\n{}", msg.content);
                if !msg.images.is_empty() {
                    write!(section, "\n[{} image attachments]", msg.images.len())?;
                }
                sections.push(section);
            }
            if mode != Mode::Messages {
                for proposal in &msg.tool_calls {
                    sections.push(format!(
                        "## Tool command\n\n{}",
                        ChatTranscript::expression(proposal)
                    ));
                }
            }
        }
        Ok(sections.join("\n\n"))
    }
}

impl ChatStore {
    /// Never synthesize a missing request from the current chat settings.
    pub fn request_json(
        &self,
        id: AgentChatThreadId,
        revision: u64,
        include_tools: bool,
    ) -> Result<String> {
        let history = self.history(id)?;
        for (index, event) in history.iter().enumerate().rev() {
            if event.revision > revision {
                continue;
            }
            let mut body = match &event.change {
                ChatChange::Progress(ChatProgress::Requested(body)) => body.clone(),
                ChatChange::Progress(ChatProgress::RequestMetadata {
                    settings,
                    message_count,
                    ..
                }) => {
                    use cloud_terrastodon_ollama_types::OllamaMessage;
                    use cloud_terrastodon_ollama_types::OllamaMessageRole;
                    let chat = ChatSnapshot::replay(&history[..index])?;
                    let mut body = settings.clone();
                    if *message_count == chat.messages.len() + 1 {
                        body.messages.push(OllamaMessage::new(
                            OllamaMessageRole::System,
                            chat.model_system_prompt(),
                        ));
                    }
                    eyre::ensure!(
                        body.messages.len() + chat.messages.len() == *message_count,
                        "Recorded request does not match the preceding context"
                    );
                    body.messages
                        .extend(chat.messages.into_iter().map(|m| m.message));
                    body
                }
                _ => continue,
            };
            if !include_tools {
                body.tools.clear();
            }
            return Ok(facet_json::to_string_pretty(&body)?);
        }
        eyre::bail!("No model request was recorded through revision {revision}");
    }
}
