use crate::agent_chat::PendingChatReview;
use crate::app::MyApp;
use crate::authorization_review::AuthorizationReview;
use crate::authorization_session::AuthorizationSession;
use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::background_load;
use crate::notebook_cell::NotebookCellOutput;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::rule_history_view::RuleHistoryView;
use crate::rule_match_row::RuleMatchRow;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::RuleCheckId;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::RulePhase;
use cloud_terrastodon_shell::SafetyHistoryArgs;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet::Facet;
use std::sync::Arc;
use std::time::Duration;

/// Only the stable check ID and selected view travel through tab navigation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum AuthorizationRequestView {
    Overview,
    Rules,
}

impl AuthorizationRequestView {
    pub fn target(self, check: RuleCheckId) -> PortalTabTarget {
        PortalTabTarget::AuthorizationRequest { check, view: self }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Rules => "Rules",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Authorization request",
            Self::Rules => "Request rules",
        }
    }

    fn key(store: &AgentApprovalStore, check: RuleCheckId) -> Id {
        Id::new(("recorded-check", store.decision_log_path(), check))
    }

    pub fn refresh(ui: &mut Ui, app: &MyApp, check: RuleCheckId) {
        let store = app.agent_chat.approval_store();
        if let Some(snapshot) = AuthorizationSession::for_store(ui.ctx(), &store).get(check) {
            RuleMatchRow::refresh(ui, &store, &snapshot);
        }
        background_load::forget::<Option<RuleHistoryEntry>>(ui.ctx(), Self::key(&store, check));
    }

    fn snapshot(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        check: RuleCheckId,
    ) -> Option<AuthorizationSnapshot> {
        if let Some(snapshot) = AuthorizationSession::for_store(ui.ctx(), store).get(check) {
            return Some(snapshot);
        }
        let store = store.clone();
        match background_load::load(ui, Self::key(&store, check), 0, Duration::MAX, move |_| {
            let args = SafetyHistoryArgs {
                check: Some(check),
                ..Default::default()
            };
            Ok(Arc::new(args.list(&store)?.pop()))
        }) {
            Ok(Some(saved)) => {
                if let Some(entry) = saved.as_ref() {
                    return Some(AuthorizationSnapshot::recorded(entry, None, None));
                }
                ui.weak("This check is no longer in the recent history for this workspace.");
            }
            Ok(None) => {
                ui.weak("Loading authorization check…");
            }
            Err(error) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("Cannot load this check · {error:#}"),
                );
            }
        }
        None
    }

    pub fn show(self, ui: &mut Ui, app: &mut MyApp, check: RuleCheckId) {
        let store = app.agent_chat.approval_store();
        let Some(mut snapshot) = Self::snapshot(ui, &store, check) else {
            return;
        };
        if app.egui_config.demo_mode {
            snapshot.request = None;
            snapshot.draft = None;
        }
        let executor = app.executor.clone();
        let scope = executor.cancellation();
        let mut open = None;
        ui.push_id((check, app.egui_config.demo_mode), |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(entry) = &snapshot.recorded {
                    ui.strong(&entry.command);
                    ui.separator();
                    ui.label(format!("{:?} · {:?}", entry.surface, entry.origin));
                    ui.separator();
                    let gate = match entry.phase {
                        RulePhase::Admission => "Execution",
                        RulePhase::Disclosure => "Disclosure",
                    };
                    ui.strong(format!("{gate} · {} at check time", entry.decision.label()));
                    ui.label(entry.checked_at.to_string());
                    if let Some(tab) = snapshot.tab {
                        ui.label(format!("Source tab {}", tab.0));
                    }
                } else if let Some(request) = &snapshot.request {
                    ui.strong(request.operation());
                }
                open = PortalTabOpen::from_navigation_response(&ui.link(format!("Profile · {}", snapshot.profile)), || {
                    PortalTabTarget::RuleProfile { profile: snapshot.profile.clone(), rule: None }
                });
            });
            ui.separator();
            if snapshot.request.is_none() {
                ui.weak("Only metadata and recorded matches are available. Values and drafts stay in the originating session and protected inputs are never captured.");
            }
            match self {
                Self::Overview => {
                    match PendingChatReview::show(ui, app, &snapshot) {
                        Ok((true, navigation)) => { open = navigation.or(open.take()); return; }
                        Err(error) => { ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}")); }
                        _ => {}
                    }
                    if let Some(entry) = &snapshot.recorded {
                        ScrollArea::vertical().id_salt("check-details").max_height(168.).show(ui, |ui| {
                            open = RuleHistoryView::details(ui, entry).or(open.take());
                        });
                    }
                    ui.separator();
                    AuthorizationReview::explain_resource_ownership(ui, &snapshot);
                    open = AuthorizationReview::tabs(ui, &snapshot, scope, None).or(open.take());
                }
                Self::Rules => {
                    if let Some(entry) = &snapshot.recorded {
                        ui.strong("Recorded matches");
                        open = RuleHistoryView::matched_rules(ui, entry).or(open.take());
                    }
                    if snapshot.request.is_some() {
                        ui.separator();
                        ui.strong("Current profile");
                        if let Some(rows) = RuleMatchRow::load(ui, &store, &snapshot, scope) {
                            open = RuleMatchRow::explain(ui, &rows, &snapshot).or(open.take());
                            open = RuleMatchRow::table(ui, &rows).or(open.take());
                        }
                    } else if let Some(entry) = &snapshot.recorded && !entry.contributions.is_empty() {
                        let preview = NotebookCellOutput::preview(CliOutput::facet(entry.contributions.clone()), false);
                        let _ = preview.show_embedded(ui, ui.make_persistent_id("contributions"), ui.available_height(), false, scope, |_, _| {});
                    }
                }
            }
        });
        if let Some(open) = open {
            open.apply(app);
        }
    }
}
