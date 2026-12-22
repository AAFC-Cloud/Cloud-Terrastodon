use crate::authorization_draft::AuthorizationDraft;
use crate::authorization_request_view::AuthorizationRequestView;
use crate::authorization_session::AuthorizationSession;
use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::notebook_cell::NotebookCellOutput;
use crate::notebook_cell::NotebookOutputAction;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::rule_history_view::RuleHistoryView;
use crate::rule_match_row::RuleMatchRow;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleVerdict;
use eframe::egui::Ui;
use eframe::egui::vec2;
use teamy_cancellation::CancellationScope;

/// Inspection tabs shared by the live editor and the read-only request page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AuthorizationReview {
    Summary,
    Request,
    Draft,
    Recorded,
    Rules,
}

impl AuthorizationReview {
    pub fn inline(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        profile: &CommandProfileId,
        request: &OperationAuthorizationDecisionRequest,
        draft: AuthorizationDraft,
        scope: &CancellationScope,
    ) -> Option<PortalTabOpen> {
        let session = AuthorizationSession::for_store(ui.ctx(), store);
        let binding = ui.make_persistent_id((
            "authorization-check",
            &request.scope_context,
            draft.phase(),
            profile,
        ));
        let id = ui.data(|data| data.get_temp(binding));
        let Some(snapshot) = session.review(id, profile, request, draft) else {
            ui.weak(
                "Request values and draft are hidden because this operation has protected inputs.",
            );
            return None;
        };
        if id != Some(snapshot.id) {
            ui.data_mut(|data| data.insert_temp(binding, snapshot.id));
        }
        ui.push_id(snapshot.id, |ui| {
            let mut open = None;
            ui.horizontal_wrapped(|ui| {
                let link = ui
                    .link("Open request")
                    .tooltip_above("Inspect the authorization request in its own page");
                open = PortalTabOpen::from_navigation_response(&link, || {
                    AuthorizationRequestView::Overview.target(snapshot.id)
                });
                ui.separator();
                let profile = &snapshot.profile;
                open = PortalTabOpen::from_navigation_response(
                    &ui.link(format!("Profile · {profile}")),
                    || PortalTabTarget::RuleProfile {
                        profile: profile.clone(),
                        rule: None,
                    },
                )
                .or(open.take());
            });
            Self::tabs(ui, &snapshot, scope, Some(store)).or(open)
        })
        .inner
    }

    pub fn tabs(
        ui: &mut Ui,
        snapshot: &AuthorizationSnapshot,
        scope: &CancellationScope,
        live: Option<&AgentApprovalStore>,
    ) -> Option<PortalTabOpen> {
        // The tab controls keep their geometry and widget IDs while a background
        // preview appears, disappears, or gains a matching proposal.
        let inline = live.is_some();
        let id = ui.make_persistent_id(("review-tab", snapshot.id, inline));
        let mut view = ui.data(|data| data.get_temp(id)).unwrap_or(if inline {
            Self::Summary
        } else if snapshot.request.is_some() {
            Self::Request
        } else {
            Self::Recorded
        });
        ui.horizontal_wrapped(|ui| {
            if inline {
                ui.selectable_value(&mut view, Self::Summary, "Summary");
            }
            if snapshot.request.is_some() {
                ui.selectable_value(&mut view, Self::Request, "Request");
            }
            if snapshot.draft.is_some() {
                ui.selectable_value(&mut view, Self::Draft, "Response draft");
            }
            if snapshot.recorded.is_some() {
                ui.selectable_value(&mut view, Self::Recorded, "Recorded check");
            }
            if inline {
                ui.selectable_value(&mut view, Self::Rules, "Rules");
            }
        });
        ui.data_mut(|data| data.insert_temp(id, view));
        let height = if inline {
            252.0
        } else {
            ui.available_height().max(220.)
        };
        let output = match view {
            Self::Summary => {
                let mut open = None;
                if let Some(rows) = RuleMatchRow::load(ui, live?, snapshot, scope) {
                    open = RuleMatchRow::explain(ui, &rows, snapshot);
                }
                if let Some(entry) = &snapshot.recorded {
                    if entry.decision == RuleVerdict::Ask && entry.contributions.is_empty() {
                        ui.weak("At check time, no active rule decided this request. The default is Ask when no usable grant covers it.");
                    } else if !entry.contributions.is_empty() {
                        ui.weak("At check time");
                        open = RuleHistoryView::matched_rules(ui, entry).or(open);
                    }
                } else {
                    ui.weak("No check was linked to this review in this window. The rule preview uses the current profile.");
                }
                return open;
            }
            Self::Request => CliOutput::facet(snapshot.request.as_deref()?.clone()),
            Self::Draft => {
                ui.weak("Last draft in this window. Only Submit on the original review can send a response.");
                snapshot.draft.as_ref()?.output()
            }
            Self::Recorded => CliOutput::facet(snapshot.recorded.as_deref()?.clone()),
            Self::Rules => {
                let store = live?;
                if ui.small_button("Recheck rules").clicked() {
                    RuleMatchRow::refresh(ui, store, snapshot);
                }
                let rows = RuleMatchRow::load(ui, store, snapshot, scope)?;
                return ui
                    .allocate_ui(vec2(ui.available_width(), height), |ui| {
                        RuleMatchRow::table(ui, &rows)
                    })
                    .inner;
            }
        };
        let presentation = id.with(("presentation", view));
        let revision = if view == Self::Draft {
            snapshot.draft_revision
        } else {
            0
        };
        let action = ui
            .push_id((view, revision), |ui| {
                NotebookCellOutput::preview(output, false).show_embedded(
                    ui,
                    presentation,
                    height,
                    false,
                    scope,
                    |_, _| {},
                )
            })
            .inner;
        if let Some(NotebookOutputAction::Open(open)) = action {
            Some(open)
        } else {
            None
        }
    }
}
