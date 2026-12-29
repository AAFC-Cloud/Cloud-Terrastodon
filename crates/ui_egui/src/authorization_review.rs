use crate::agent_chat::PendingChatReview;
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
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleVerdict;
use eframe::egui::Id;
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
        request: &AuthorizationDecisionRequest,
        draft: AuthorizationDraft,
        scope: &CancellationScope,
    ) -> Option<PortalTabOpen> {
        Self::inline_at(ui, store, profile, request, draft, scope, None)
    }

    pub fn inline_at(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        profile: &CommandProfileId,
        request: &AuthorizationDecisionRequest,
        draft: AuthorizationDraft,
        scope: &CancellationScope,
        pending: Option<(PendingChatReview, usize)>,
    ) -> Option<PortalTabOpen> {
        let session = AuthorizationSession::for_store(ui.ctx(), store);
        let binding = ui.make_persistent_id((
            "authorization-check",
            request.scope_context(),
            draft.phase(),
            profile,
        ));
        let binding = pending.map_or(binding, |key| {
            Id::new(("pending-check", key, profile, store.decision_log_path()))
        });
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
        if let Some((review, _)) = pending {
            review.bind(ui, snapshot.id);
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
                Self::explain_resource_ownership(ui, snapshot);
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
                let key = id.with(("draft-rule", snapshot.draft_revision));
                let preview = ui
                    .data(|d| d.get_temp::<Option<String>>(key))
                    .unwrap_or_else(|| {
                        let preview = snapshot
                            .draft
                            .as_ref()?
                            .preview(snapshot.request.as_deref()?);
                        ui.data_mut(|d| d.insert_temp(key, preview.clone()));
                        preview
                    });
                if let Some(source) = preview {
                    eframe::egui::ScrollArea::vertical()
                        .id_salt("draft-source")
                        .max_height(170.)
                        .show(ui, |ui| {
                            ui.monospace(source);
                        });
                }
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

    /// Read-only explanation when an execution request references revoked or
    /// unowned resources (for example, a live handle owned by another notebook
    /// cell), so users can see why a matching `permit` rule still fell back to
    /// `Ask`.
    pub fn explain_resource_ownership(ui: &mut Ui, snapshot: &AuthorizationSnapshot) {
        let Some(AuthorizationDecisionRequest::Execution(exec)) = snapshot.request.as_deref()
        else {
            return;
        };
        let caller = exec.effective_caller();
        let mut resources: Vec<&ResourceDescriptor> = Vec::new();
        for resource in exec
            .referenced_resources()
            .filter(|r| r.revoked)
            .chain(exec.unowned_resources())
        {
            if !resources.contains(&resource) {
                resources.push(resource);
            }
        }
        if resources.is_empty() {
            return;
        }
        let any_revoked = resources.iter().any(|r| r.revoked);
        if any_revoked {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Blocked by revoked resource(s)",
            );
        } else {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Requires resource authorization (unowned resource)",
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("Caller");
            ui.monospace(format_caller_principal(&caller));
        });
        for resource in resources {
            ui.horizontal_wrapped(|ui| {
                let heading = match &resource.label {
                    Some(label) if !label.is_empty() => {
                        format!("{:?} · {label} ({})", resource.kind, resource.id)
                    }
                    _ => format!("{:?} ({})", resource.kind, resource.id),
                };
                ui.monospace(heading);
                if resource.revoked {
                    ui.colored_label(ui.visuals().error_fg_color, "revoked");
                }
                ui.weak("owned by");
                ui.monospace(format_owner_relative(&caller, &resource.owner));
                if !resource.required_rights.is_empty() {
                    let rights = resource
                        .required_rights
                        .iter()
                        .map(|right| format!("{right:?}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    ui.weak(format!("needs {rights}"));
                }
            });
        }
        if !any_revoked {
            ui.weak(
                "A permit rule without explicit resource grants covering these rights cannot authorize unowned resources and falls back to Ask.",
            );
        }
    }
}

fn format_caller_principal(principal: &CallerPrincipal) -> String {
    match principal {
        CallerPrincipal::Human => "Human".to_owned(),
        CallerPrincipal::AnonymousAgent => "AnonymousAgent".to_owned(),
        CallerPrincipal::AgentChat { chat_id } => format!("AgentChat ({chat_id})"),
        CallerPrincipal::NotebookCell {
            notebook_id,
            cell_id,
            origin,
            chat_id,
        } => {
            if let Some(chat_id) = chat_id {
                format!(
                    "NotebookCell {cell_id} (notebook {notebook_id}, {origin:?}, chat {chat_id})"
                )
            } else {
                format!("NotebookCell {cell_id} (notebook {notebook_id}, {origin:?})")
            }
        }
    }
}

fn format_owner_relative(caller: &CallerPrincipal, owner: &CallerPrincipal) -> String {
    if let (
        CallerPrincipal::NotebookCell {
            notebook_id: caller_notebook,
            cell_id: caller_cell,
            ..
        },
        CallerPrincipal::NotebookCell {
            notebook_id: owner_notebook,
            cell_id: owner_cell,
            origin,
            chat_id,
        },
    ) = (caller, owner)
        && caller_notebook == owner_notebook
        && caller_cell != owner_cell
    {
        return if let Some(chat_id) = chat_id {
            format!(
                "NotebookCell {owner_cell} (same notebook {owner_notebook}, different cell, {origin:?}, chat {chat_id})"
            )
        } else {
            format!(
                "NotebookCell {owner_cell} (same notebook {owner_notebook}, different cell, {origin:?})"
            )
        };
    }
    format_caller_principal(owner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::ResourceCapabilityRight;
    use cloud_terrastodon_execution::ResourceKind;
    use cloud_terrastodon_shell::AgentRuleState;
    use cloud_terrastodon_shell::RuleCheckId;
    use cloud_terrastodon_shell::RuleMatchPreview;
    use cloud_terrastodon_shell::RulePhase;
    use eframe::egui::CentralPanel;
    use eframe::egui::Context;
    use eframe::egui::FullOutput;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use std::collections::BTreeMap;
    use std::slice;
    use std::sync::Arc;

    fn rendered_texts(output: &FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn summary_explains_cross_cell_unowned_resource_and_incomplete_permit() {
        let caller = CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".to_owned(),
            cell_id: "cell-2".to_owned(),
            origin: ExecutionOrigin::User,
            chat_id: None,
        };
        let owner = CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".to_owned(),
            cell_id: "cell-1".to_owned(),
            origin: ExecutionOrigin::User,
            chat_id: None,
        };
        let exec = OperationAuthorizationDecisionRequest {
            caller: Some(caller),
            argument_provenance: BTreeMap::new(),
            pipeline_input: None,
            resources: vec![ResourceDescriptor {
                kind: ResourceKind::LiveStreamHandle,
                id: "stream-1".to_owned(),
                owner,
                live_handle_id: None,
                generation: 0,
                rights: vec![
                    ResourceCapabilityRight::Read,
                    ResourceCapabilityRight::Subscribe,
                ],
                required_rights: vec![
                    ResourceCapabilityRight::Read,
                    ResourceCapabilityRight::Subscribe,
                ],
                revoked: false,
                label: Some("teamy-transcriber listen".to_owned()),
            }],
            operation: "cloud_terrastodon_shell::MapCommand".to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: None,
            origin: ExecutionOrigin::User,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        };
        let profile = CommandProfileId::new("default").unwrap();
        let snapshot = AuthorizationSnapshot {
            id: RuleCheckId::new(),
            tab: None,
            profile: profile.clone(),
            phase: RulePhase::Admission,
            recorded: None,
            request: Some(Arc::new(AuthorizationDecisionRequest::execution(exec))),
            draft: None,
            draft_revision: 0,
        };
        let row = RuleMatchRow {
            profile,
            rule: RuleMatchPreview {
                id: "permit-human-read".parse().unwrap(),
                revision: 1,
                state: AgentRuleState::Enabled,
                verdict: Some(RuleVerdict::Permit),
                limitation: Some("Missing authorization for LiveStreamHandle stream-1".to_owned()),
            },
            state: "Enabled",
            result: "Matches",
            decision: "permit",
        };
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            CentralPanel::default().show(ui, |ui| {
                AuthorizationReview::explain_resource_ownership(ui, &snapshot);
                let _ = RuleMatchRow::explain(ui, slice::from_ref(&row), &snapshot);
            });
        });
        let joined = rendered_texts(&output).join("\n");
        output.textures_delta.clear();
        assert!(
            joined.contains("Requires resource authorization (unowned resource)"),
            "{joined}"
        );
        assert!(
            joined.contains("same notebook nb-1, different cell"),
            "{joined}"
        );
        assert!(joined.contains("needs Read, Subscribe"), "{joined}");
        assert!(joined.contains("Incomplete permit"), "{joined}");
        assert!(
            joined.contains("Missing authorization for LiveStreamHandle stream-1"),
            "{joined}"
        );
    }
}
