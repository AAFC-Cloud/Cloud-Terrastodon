use eframe::egui::TextureHandle;

/// One visible transcript entry owned by a window-local thread.
pub(super) struct AgentChatEntry {
    pub label: &'static str,
    pub text: String,
    pub thumbnails: Vec<TextureHandle>,
}

impl AgentChatEntry {
    pub(super) fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self {
            label,
            text: text.into(),
            thumbnails: Vec::new(),
        }
    }
}
