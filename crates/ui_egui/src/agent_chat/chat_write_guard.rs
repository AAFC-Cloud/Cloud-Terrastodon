use super::durable_chat::invalidate_chat;
use cloud_terrastodon_shell::AgentChatThreadId;
use eframe::egui::Context;
use eframe::egui::Id;

/// Owns one pending write until the worker exits, including during unwinding.
pub(super) struct ChatWriteGuard {
    ctx: Context,
    id: AgentChatThreadId,
}

impl ChatWriteGuard {
    pub(super) fn begin(ctx: &Context, id: AgentChatThreadId) -> Self {
        let writing = Id::new(("chat-projection", id)).with("writing");
        ctx.data_mut(|data| *data.get_temp_mut_or_default::<u32>(writing) += 1);
        Self {
            ctx: ctx.clone(),
            id,
        }
    }

    pub(super) fn pending(ctx: &Context, id: AgentChatThreadId) -> bool {
        let writing = Id::new(("chat-projection", id)).with("writing");
        ctx.data(|data| data.get_temp::<u32>(writing).is_some())
    }
}

impl Drop for ChatWriteGuard {
    fn drop(&mut self) {
        let key = Id::new(("chat-projection", self.id));
        let writing = key.with("writing");
        self.ctx.data_mut(|data| {
            let count = data.get_temp_mut_or_default::<u32>(writing);
            *count = count.saturating_sub(1);
            if *count == 0 {
                data.remove::<u32>(writing);
            }
            if std::thread::panicking() {
                data.insert_temp(
                    Id::new(("chat-error", self.id)),
                    "Chat write failed unexpectedly.".to_owned(),
                );
            }
            invalidate_chat(data, key);
        });
        self.ctx.request_repaint();
    }
}
