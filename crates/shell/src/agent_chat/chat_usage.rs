use super::{ChatContextDraftId, ChatLimits, ChatMessage, ChatSnapshot};
use eyre::Result;
use facet::Facet;

/// Offline text estimate. Image encoding, tool schemas and model templates are excluded.
#[derive(Clone, Debug, Facet)]
pub struct ChatUsage {
    pub revision: u64,
    pub estimated_percent: Option<u64>,
    pub limits: ChatLimits,
    pub draft: Option<ChatContextDraftId>,
    pub message_count: usize,
    pub image_count: usize,
    pub estimated_text_tokens: u64,
    pub estimated_remaining: Option<u64>,
    pub last_inference: super::ChatMeasurement,
    pub estimated_message_tokens: Vec<u64>,
    pub effective_share_tokens: u64,
}
impl ChatSnapshot {
    pub fn usage(&self, draft: Option<ChatContextDraftId>) -> Result<ChatUsage> {
        let messages: &[ChatMessage] = match draft {
            None => &self.messages,
            Some(id) => {
                &self
                    .context_draft(id)
                    .ok_or_else(|| eyre::eyre!("Unknown context draft {id}"))?
                    .messages
            }
        };
        let mut bytes = self.system_prompt.len();
        let mut estimated_message_tokens = Vec::with_capacity(messages.len());
        for message in messages {
            let size = text_bytes(&message.message)?;
            bytes = bytes.saturating_add(size);
            estimated_message_tokens.push((size as u64).div_ceil(4));
        }
        if draft.is_none()
            && let Some(batch) = &self.batch
        {
            bytes = bytes.saturating_add(text_bytes(&batch.message)?);
            for call in self.calls.iter().rev().take(batch.message.tool_calls.len()) {
                if let Some(reply) = &call.model_reply {
                    bytes = bytes.saturating_add(text_bytes(&reply.message)?);
                }
            }
        }
        let estimated_text_tokens = (bytes as u64).div_ceil(4);
        let estimated_remaining = self
            .limits
            .context_tokens
            .or(self.measurement.loaded_context)
            .map(|n| n.saturating_sub(estimated_text_tokens));
        Ok(ChatUsage {
            revision: self.status.revision,
            estimated_percent: self
                .limits
                .context_tokens
                .or(self.measurement.loaded_context)
                .and_then(|n| estimated_text_tokens.saturating_mul(100).checked_div(n)),
            limits: self.limits.clone(),
            draft,
            message_count: messages.len(),
            image_count: messages.iter().map(|m| m.message.images.len()).sum(),
            estimated_text_tokens,
            estimated_remaining,
            estimated_message_tokens,
            last_inference: self.measurement.clone(),
            effective_share_tokens: self
                .limits
                .share_tokens
                .min(estimated_remaining.unwrap_or(u64::MAX)),
        })
    }
}

fn text_bytes(message: &cloud_terrastodon_ollama_types::OllamaMessage) -> Result<usize> {
    Ok(message.content.len()
        + message.thinking.as_ref().map_or(0, String::len)
        + message.tool_name.as_ref().map_or(0, String::len)
        + facet_json::to_string(&message.tool_calls)?.len())
}

#[test]
fn image_payload_is_not_text() -> Result<()> {
    use cloud_terrastodon_ollama_types::{OllamaImage, OllamaMessage, OllamaMessageRole};
    let mut message = OllamaMessage::new(OllamaMessageRole::User, "test");
    let size = text_bytes(&message)?;
    message.images.push(OllamaImage::from_bytes(&[0; 1024])?);
    assert_eq!(size, text_bytes(&message)?);
    Ok(())
}
