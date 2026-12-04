use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_tool_result::AgentChatToolResult;
use eframe::egui::TextureHandle;

/// One visible transcript entry owned by a window-local thread.
pub(super) struct AgentChatEntry {
    pub label: &'static str,
    pub text: String,
    pub estimated_text_tokens: Option<u64>,
    pub thumbnails: Vec<TextureHandle>,
    pub tool_result: Option<AgentChatToolResult>,
    pub pipeline_review: Option<AgentChatPipelineReview>,
}

impl AgentChatEntry {
    pub(super) fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self {
            label,
            text: text.into(),
            estimated_text_tokens: None,
            thumbnails: Vec::new(),
            tool_result: None,
            pipeline_review: None,
        }
    }

    pub(super) fn tool_command(command: String) -> Self {
        Self::new("Tool command", command)
    }

    pub(super) fn tool_result(result: AgentChatToolResult) -> Self {
        Self {
            tool_result: Some(result),
            ..Self::new("Tool result", "")
        }
    }
}
