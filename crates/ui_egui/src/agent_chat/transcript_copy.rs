use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::durable_page::DurablePage;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::agent_chat::ChatMessageId;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatTranscriptMode as Mode;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Ui;
use eframe::egui::{self};
use eyre::Result;
use std::collections::HashSet;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Default)]
pub(super) struct TranscriptCopy {
    notice: Option<String>,
    selecting: bool,
    selected: HashSet<ChatMessageId>,
}

impl TranscriptCopy {
    /// Explicit local copy actions never change the model-visible transcript.
    pub(super) fn tool_command(
        ui: &Ui,
        command: &str,
        result: Option<&AgentChatToolResult>,
        local_text: Option<&str>,
        scope: &CancellationScope,
    ) -> Result<()> {
        let mut text = command.to_owned();
        if let Some(result) = result {
            text.push_str("\n\n");
            text.push_str(&result.render_for_copy(scope)?);
        } else if let Some(output) = local_text {
            text.push_str("\n\n");
            text.push_str(&plain_message_text(output));
        }
        ui.ctx().copy_text(text);
        Ok(())
    }

    fn key(chat: &ChatSnapshot, history: bool) -> egui::Id {
        egui::Id::new(("transcript-selection", chat.status.chat_id, history))
    }

    pub fn toolbar(
        ui: &mut Ui,
        page: &DurablePage<'_>,
        chat: &ChatSnapshot,
        history: bool,
    ) -> Result<Self> {
        let key = Self::key(chat, history);
        let mut state = ui.data(|d| d.get_temp::<Self>(key)).unwrap_or_default();
        if state.selecting {
            state
                .selected
                .retain(|id| chat.messages.iter().any(|m| m.id == *id));
        }
        let mut mode = None;
        let mut request = None;
        ui.horizontal_wrapped(|ui| {
            let enabled = !state.selecting || !state.selected.is_empty();
            ui.add_enabled_ui(enabled, |ui| {
                if ui
                    .button(if state.selecting {
                        "Copy selected"
                    } else {
                        "Copy conversation"
                    })
                    .tooltip_above("Copies messages and the tool replies the model saw. This button always uses that format.")
                    .clicked()
                {
                    mode = Some(Mode::Model);
                }
                ui.menu_button("Copy as…", |ui| {
                    ui.weak("Choose a format to copy now.");
                    ui.weak("The main button always includes model-visible replies.");
                    for (label, value) in [
                        ("Copy messages only", Mode::Messages),
                        ("Copy with model-visible tool replies", Mode::Model),
                        ("Copy with full local results (private)", Mode::Local),
                        ("Copy with tool summaries", Mode::Summaries),
                        ("Copy with live result shapes", Mode::Shapes),
                    ] {
                        if ui.button(label).clicked() {
                            mode = Some(value);
                            ui.close();
                        }
                    }
                    if !state.selecting {
                        ui.separator();
                        for (label, tools) in [
                            ("Copy last request JSON", true),
                            ("Copy last request JSON without tools", false),
                        ] {
                            if ui.button(label).clicked() {
                                request = Some(tools);
                                ui.close();
                            }
                        }
                    }
                });
            });
            if ui
                .toggle_value(&mut state.selecting, "Select messages")
                .changed()
            {
                state.selected.clear();
            }
            if state.selecting {
                ui.weak(format!("{} selected", state.selected.len()));
            }
        });
        let store = page.rules.chats();
        if let Some(mode) = mode {
            let result = (|| -> Result<String> {
                let session = (mode == Mode::Shapes)
                    .then(|| store.session(chat.status.chat_id))
                    .transpose()?;
                chat.transcript(
                    mode,
                    state.selecting.then_some(&state.selected),
                    session.as_ref(),
                    page.scope,
                )
            })();
            state.notice = match result {
                Ok(text) if text.is_empty() => {
                    Some("No messages in this selection for that format.".into())
                }
                Ok(text) => {
                    ui.ctx().copy_text(text);
                    None
                }
                Err(error) => Some(format!("Copy failed · {error:#}")),
            };
        }
        if let Some(message) = &state.notice
            && ui
                .horizontal_wrapped(|ui| {
                    ui.weak(message);
                    ui.small_button("Dismiss").clicked()
                })
                .inner
        {
            state.notice = None;
        }
        if let Some(tools) = request {
            let id = chat.status.chat_id;
            let revision = chat.status.revision;
            super::durable_chat::background(ui, id, move |ctx| {
                ctx.copy_text(store.request_json(id, revision, tools)?);
                Ok(())
            });
        }
        ui.data_mut(|d| d.insert_temp(key, state.clone()));
        Ok(state)
    }
    pub fn select(&mut self, ui: &mut Ui, chat: &ChatSnapshot, id: ChatMessageId, history: bool) {
        if !self.selecting {
            return;
        }
        let mut checked = self.selected.contains(&id);
        if ui
            .add(ShellCheckbox::new(&mut checked, format!("{id}")))
            .changed()
        {
            if checked {
                self.selected.insert(id);
            } else {
                self.selected.remove(&id);
            }
            ui.data_mut(|d| d.insert_temp(Self::key(chat, history), self.clone()));
        }
    }
}
