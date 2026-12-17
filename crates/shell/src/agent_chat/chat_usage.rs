use super::ChatContextDraftId;
use super::ChatLimits;
use super::ChatMessage;
use super::ChatSnapshot;
use eyre::Result;
use facet::Facet;

/// Offline text estimate. Image encoding and model templates are excluded.
#[derive(Clone, Debug, Facet)]
pub struct ChatUsage {
    /// Last observed Ollama num_ctx, falling back to requested size before measurement.
    pub context_window_tokens: Option<u64>,
    pub model_maximum_tokens: Option<u64>,
    pub used_tokens: u64,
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
    pub headroom_tokens: u64,
    pub effective_share_tokens: u64,
    pub resolved_limits: ChatLimits,
    pub response_reserve: u64,
    pub batch_reply_tokens: u64,
}
impl ChatUsage {
    pub(super) fn share_allowance(&self, approved: Option<u64>) -> u64 {
        approved.map_or(self.effective_share_tokens, |tokens| {
            self.headroom_tokens.min(tokens)
        })
    }
}
impl ChatSnapshot {
    pub fn usage(&self, draft: Option<ChatContextDraftId>) -> Result<ChatUsage> {
        self.usage_with_policy(draft, &crate::AgentApprovalPolicy::default())
    }
    pub fn usage_with_policy(
        &self,
        draft: Option<ChatContextDraftId>,
        policy: &crate::AgentApprovalPolicy,
    ) -> Result<ChatUsage> {
        let messages: &[ChatMessage] = match draft {
            None => &self.messages,
            Some(id) => {
                &self
                    .context_draft(id)
                    .ok_or_else(|| eyre::eyre!("Unknown context draft {id}"))?
                    .messages
            }
        };
        let tools = super::ChatStore::tools_for(policy)?;
        let mut bytes = self.model_system_prompt().len();
        if !tools.is_empty() {
            bytes = bytes.saturating_add(facet_json::to_string(&tools)?.len());
        }
        let mut batch_reply_tokens = 0u64;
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
                    let size = text_bytes(&reply.message)?;
                    bytes = bytes.saturating_add(size);
                    batch_reply_tokens =
                        batch_reply_tokens.saturating_add((size as u64).div_ceil(4));
                }
            }
        }
        let estimated_text_tokens = (bytes as u64).div_ceil(4);
        let resolved_limits = self.resolved_limits(policy);
        let window = self
            .measurement
            .loaded_context
            .or(resolved_limits.context_tokens);
        // Only a pending tool batch extends the last measured prompt. A draft
        // or explicitly rewritten context must use its own estimate.
        let measured = if draft.is_none() && self.batch.is_some() {
            self.measurement
                .prompt_tokens
                .unwrap_or_default()
                .saturating_add(self.measurement.generated_tokens.unwrap_or_default())
                .saturating_add(batch_reply_tokens)
        } else {
            0
        };
        let used = estimated_text_tokens.max(measured);
        let estimated_remaining = window.map(|n| n.saturating_sub(used));
        let response_reserve = window.map_or(0, |n| (n / 4).min(1024));
        let available = estimated_remaining.map_or_else(
            || (policy.settings.unknown_context_tokens as u64).saturating_sub(batch_reply_tokens),
            |n| n.saturating_sub(response_reserve),
        );
        Ok(ChatUsage {
            context_window_tokens: window,
            model_maximum_tokens: self.measurement.model_maximum,
            used_tokens: used,
            revision: self.status.revision,
            estimated_percent: window.and_then(|n| used.saturating_mul(100).checked_div(n)),
            limits: self.limits.clone(),
            draft,
            message_count: messages.len(),
            image_count: messages.iter().map(|m| m.message.images.len()).sum(),
            estimated_text_tokens,
            estimated_remaining,
            estimated_message_tokens,
            last_inference: self.measurement.clone(),
            headroom_tokens: available,
            effective_share_tokens: available.min(resolved_limits.share_tokens.unwrap_or_default()),
            resolved_limits,
            response_reserve,
            batch_reply_tokens,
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
    use cloud_terrastodon_ollama_types::OllamaImage;
    use cloud_terrastodon_ollama_types::OllamaMessage;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;
    let mut message = OllamaMessage::new(OllamaMessageRole::User, "test");
    let size = text_bytes(&message)?;
    message.images.push(OllamaImage::from_bytes(&[0; 1024])?);
    assert_eq!(size, text_bytes(&message)?);
    Ok(())
}
