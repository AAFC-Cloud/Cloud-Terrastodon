use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::estimate_text_tokens::estimate_text_tokens;
use eframe::egui::TextureHandle;

/// One visible transcript entry owned by a window-local thread.
pub(super) struct AgentChatEntry {
    pub label: &'static str,
    pub text: String,
    /// Exact text sent to Ollama for this entry when it differs from or confirms
    /// the visible local text. `None` on `"Tool"` means a local-only notice.
    pub model_text: Option<String>,
    pub estimated_text_tokens: Option<u64>,
    pub token_rate: Option<AgentChatTokenRate>,
    pub thumbnails: Vec<TextureHandle>,
    pub tool_result: Option<AgentChatToolResult>,
    pub pipeline_review: Option<AgentChatPipelineReview>,
}

impl AgentChatEntry {
    pub(super) fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self {
            label,
            text: text.into(),
            model_text: None,
            estimated_text_tokens: None,
            token_rate: None,
            thumbnails: Vec::new(),
            tool_result: None,
            pipeline_review: None,
        }
    }

    #[cfg(test)]
    pub(super) fn assistant(text: impl Into<String>) -> Self {
        Self::assistant_with_rate(text, None)
    }

    pub(super) fn assistant_with_rate(
        text: impl Into<String>,
        token_rate: Option<AgentChatTokenRate>,
    ) -> Self {
        let text = text.into();
        let estimated_text_tokens = Some(estimate_text_tokens(&text));
        Self {
            estimated_text_tokens,
            token_rate,
            ..Self::new("Assistant", text)
        }
    }

    #[cfg(test)]
    pub(super) fn tool_command(command: String) -> Self {
        Self::tool_command_with_rate(command, None)
    }

    pub(super) fn tool_command_with_rate(
        command: String,
        token_rate: Option<AgentChatTokenRate>,
    ) -> Self {
        let estimated_text_tokens = Some(estimate_text_tokens(&command));
        Self {
            estimated_text_tokens,
            token_rate,
            ..Self::new("Tool command", command)
        }
    }

    pub(super) fn tool_result(result: AgentChatToolResult) -> Self {
        Self {
            tool_result: Some(result),
            ..Self::new("Tool result", "")
        }
    }
}
