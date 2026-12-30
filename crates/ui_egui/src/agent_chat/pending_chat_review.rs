use super::durable_chat::pending_revision;
use super::durable_chat::pump;
use super::durable_chat::show_review;
use super::durable_page::DurablePage;
use crate::app::MyApp;
use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::background_load::load_with_activity;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::RuleCheckId;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use cloud_terrastodon_shell::agent_chat::ChatState;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use std::time::Duration;

/// Local binding to the live editor. A history record alone cannot create a response.
#[derive(Clone, Copy, Debug, Hash)]
pub(crate) struct PendingChatReview {
    pub tab: PortalTabId,
    pub chat: AgentChatThreadId,
    pub call: ChatCallId,
    pub revision: u64,
    pub disclosure: bool,
}

impl PendingChatReview {
    pub fn bind(self, ui: &Ui, check: RuleCheckId) {
        ui.data_mut(|d| d.insert_temp(Id::new(("live-chat-review", check)), self));
    }

    pub fn show(
        ui: &mut Ui,
        app: &mut MyApp,
        snapshot: &AuthorizationSnapshot,
    ) -> Result<(bool, Option<PortalTabOpen>)> {
        if app.egui_config.demo_mode || snapshot.request.is_none() {
            return Ok((false, None));
        }
        let key = Id::new(("live-chat-review", snapshot.id));
        let Some(binding) = ui.data(|d| d.get_temp::<Self>(key)) else {
            return Ok((false, None));
        };
        let id = binding.chat;
        let cache_key = Id::new(("chat-projection", id));
        if let Some(one) = ui.data_mut(|d| d.remove_temp::<bool>(cache_key.with("resume"))) {
            pump(app, ui, id, one)?;
        }
        if let Some(error) = ui.data(|d| d.get_temp::<String>(Id::new(("chat-error", id)))) {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if !app
            .agent_chat
            .pending_reviews
            .get(&(binding.tab, id))
            .is_some_and(|(revision, _, _)| *revision == binding.revision)
        {
            return Ok((false, None));
        }
        let rules = app.agent_chat.approval_store();
        let store = rules.chats();
        let state = load_with_activity(
            ui,
            cache_key,
            0,
            Duration::from_millis(300),
            Some((
                &app.work_tracker,
                app.executor.cancellation(),
                "Loading conversation",
            )),
            move |_| store.shared_snapshot(id),
        )?;
        let Some(chat) = state.visible() else {
            return Ok((false, None));
        };
        let Some(call) = chat.calls.iter().find(|c| c.id == binding.call) else {
            return Ok((false, None));
        };
        if pending_revision(&chat, call) != Some(binding.revision)
            || binding.disclosure
                != matches!(chat.status.state, ChatState::AwaitingDisclosure { .. })
            || snapshot.profile != chat.status.profile && !chat.status.profile.follows_active()
        {
            return Ok((false, None));
        }
        let local = ui.make_persistent_id(("edit", snapshot.id));
        let mut edit = ui.data(|d| d.get_temp::<bool>(local)).unwrap_or(false);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut edit, false, "Inspect request");
            ui.selectable_value(&mut edit, true, "Review and submit");
        });
        ui.data_mut(|d| d.insert_temp(local, edit));
        if !edit {
            return Ok((false, None));
        }
        let mut page = DurablePage {
            tab: binding.tab,
            demo_mode: false,
            mods: Some(&mut app.mods),
            agent_chat: &mut app.agent_chat,
            rules: &rules,
            scope: app.executor.cancellation(),
            navigation: None,
        };
        ScrollArea::vertical()
            .id_salt(("live-review", snapshot.id))
            .show(ui, |ui| {
                show_review(&mut page, ui, &chat, call, binding.revision)
            })
            .inner?;
        Ok((true, page.navigation))
    }
}
