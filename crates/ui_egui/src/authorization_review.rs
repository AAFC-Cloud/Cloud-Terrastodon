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
use crate::saved_grant_row::SavedGrantRow;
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
    SavedGrants,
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
        let is_execution = matches!(
            snapshot.request.as_deref(),
            Some(AuthorizationDecisionRequest::Execution(_))
        );
        let id = ui.make_persistent_id(("review-tab", snapshot.id, inline));
        let mut view = ui.data(|data| data.get_temp(id)).unwrap_or(if inline {
            Self::Summary
        } else if snapshot.request.is_some() {
            Self::Request
        } else {
            Self::Recorded
        });
        if view == Self::SavedGrants && (!inline || !is_execution) {
            view = if inline { Self::Summary } else { Self::Request };
        }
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
                if is_execution {
                    ui.selectable_value(&mut view, Self::SavedGrants, "Saved grants");
                }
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
            Self::SavedGrants => {
                let store = live?;
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Refresh grants").clicked() {
                        SavedGrantRow::refresh(ui, store, snapshot);
                    }
                    ui.weak(
                        "Saved grants live in decision-log.ndjson and can also be managed in Notebook -> Permissions -> Saved grants; Rules only shows approvals.json shell rules.",
                    );
                });
                SavedGrantRow::show_revoke_status(ui, store, snapshot);
                let rows = SavedGrantRow::load(ui, store, snapshot)?;
                if rows.is_empty() {
                    ui.weak("No saved grants recorded for this operation.");
                    return None;
                }
                let mut revoke = None;
                let revoking = SavedGrantRow::is_revoking(ui, store, snapshot);
                let open = ui
                    .allocate_ui(vec2(ui.available_width(), height), |ui| {
                        SavedGrantRow::table(ui, &rows, revoking, &mut revoke)
                    })
                    .inner;
                if let Some(permit_id) = revoke {
                    SavedGrantRow::revoke(ui, store, snapshot, permit_id);
                }
                return open;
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

    #[test]
    fn saved_grants_classify_matching_and_exact_mismatch_reasons() -> eyre::Result<()> {
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
        use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
        use cloud_terrastodon_execution::OperationAuthorizationScope;
        use cloud_terrastodon_execution::PipelineInputAuthorization;
        use cloud_terrastodon_execution::PipelineInputMatch;
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        use facet_value::Value;
        use jiff::Span;
        use jiff::Timestamp;

        let now: Timestamp = "2026-06-01T12:00:00Z".parse()?;
        let earlier: Timestamp = "2026-06-01T10:00:00Z".parse()?;
        let op = "example::Speak";
        let snapshot = TransitiveActionSubspaceSnapshot {
            operation: op.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Write],
            children: Vec::new(),
        };
        let mut request = OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: BTreeMap::new(),
            pipeline_input: Some(PipelineInputAuthorization {
                shape: "String".to_owned(),
                canonical_value: Some(Value::from("second sentence")),
                value_digest: None,
                bound_field: Some("text".to_owned()),
                resource: None,
                provenance: Default::default(),
            }),
            resources: Vec::new(),
            operation: op.to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: Some(CanonicalOperationArguments::from_json_str(
                r#"{"text":"second sentence"}"#,
            )?),
            presented_arguments: None,
            subspace_snapshot: Some(snapshot.clone()),
            origin: ExecutionOrigin::User,
            scope_context: OperationAuthorizationScopeContext::default().with_notebook_id("nb-1"),
            parent_permit: None,
        };

        let make_permit = |note: &str| OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: op.to_owned(),
            granted_at: earlier,
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: snapshot.clone(),
            rule_id: None,
            note: Some(note.to_owned()),
        };

        let log = OperationAuthorizationDecisionLog::in_memory();

        let matching = make_permit("matching");
        log.record_decision(OperationAuthorizationDecisionResponse::permit(matching))?;

        let mut scope_mismatch = make_permit("scope");
        scope_mismatch.scope = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent);
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            scope_mismatch,
        ))?;

        let mut arg_mismatch = make_permit("arg");
        arg_mismatch.argument_match = OperationAuthorizationArgumentMatch::StructurallyEquivalent(
            CanonicalOperationArguments::from_json_str(r#"{"text":"first sentence"}"#)?,
        );
        log.record_decision(OperationAuthorizationDecisionResponse::permit(arg_mismatch))?;

        let mut pipe_mismatch = make_permit("pipe");
        pipe_mismatch.pipeline_match = Some(PipelineInputMatch::ExactValueDigest {
            shape: "String".to_owned(),
            value_digest: PipelineInputAuthorization::compute_value_digest(&Value::from(
                "first sentence",
            )),
        });
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            pipe_mismatch,
        ))?;

        let mut drift = make_permit("drift");
        drift.approved_subspace_snapshot = TransitiveActionSubspaceSnapshot {
            operation: op.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Read],
            children: Vec::new(),
        };
        log.record_decision(OperationAuthorizationDecisionResponse::permit(drift))?;

        let revoked = make_permit("revoked");
        let revoked_id = revoked.permit_id;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(revoked))?;
        log.revoke_permit(revoked_id, now, None)?;

        let mut expired = make_permit("expired");
        expired.grant_timespan = Some(Span::new().hours(1));
        log.record_decision(OperationAuthorizationDecisionResponse::permit(expired))?;

        let mut exhausted = make_permit("exhausted");
        exhausted.max_uses = Some(1);
        let exhausted_id = exhausted.permit_id;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(exhausted))?;
        log.record_use(exhausted_id, op, earlier)?;

        let rows = SavedGrantRow::collect(&log, &request, now)?;
        let by_note = |note: &str| {
            rows.iter()
                .find(|row| row.note.as_deref() == Some(note))
                .unwrap_or_else(|| panic!("missing row for {note}"))
        };
        assert_eq!(by_note("matching").match_status, "Matches");
        assert_eq!(by_note("matching").scope, "Global (Human)");
        assert_eq!(by_note("matching").arguments, "Any arguments");
        assert_eq!(by_note("matching").input, "Any");
        assert_eq!(by_note("scope").match_status, "Scope mismatch");
        assert_eq!(by_note("arg").match_status, "Argument mismatch");
        assert_eq!(by_note("pipe").match_status, "Pipeline input mismatch");
        assert_eq!(by_note("pipe").input, "Pinned digest (String)");
        assert_eq!(by_note("drift").match_status, "Snapshot drift");
        assert_eq!(by_note("revoked").match_status, "Revoked");
        assert_eq!(by_note("expired").match_status, "Expired");
        assert_eq!(by_note("exhausted").match_status, "Exhausted");
        assert_eq!(by_note("exhausted").uses, "1 / 1");

        // Adding an unowned resource turns the previously matching permit into Missing resource grant.
        request.resources.push(ResourceDescriptor {
            kind: ResourceKind::LiveStreamHandle,
            id: "stream-9".to_owned(),
            owner: CallerPrincipal::AgentChat {
                chat_id: "other".to_owned(),
            },
            live_handle_id: None,
            generation: 0,
            rights: vec![ResourceCapabilityRight::Read],
            required_rights: vec![ResourceCapabilityRight::Read],
            revoked: false,
            label: None,
        });
        let rows_with_resource = SavedGrantRow::collect(&log, &request, now)?;
        let matching_row = rows_with_resource
            .iter()
            .find(|row| row.note.as_deref() == Some("matching"))
            .unwrap();
        assert_eq!(matching_row.match_status, "Missing resource grant");
        Ok(())
    }

    #[tokio::test]
    async fn saved_grants_tab_renders_and_revokes_saved_permit() -> eyre::Result<()> {
        use crate::authorization_draft::AuthorizationDraft;
        use crate::registry_view::tests::hit;
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
        use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
        use cloud_terrastodon_execution::OperationAuthorizationScope;
        use cloud_terrastodon_execution::PipelineInputAuthorization;
        use cloud_terrastodon_execution::PipelineInputMatch;
        use cloud_terrastodon_execution::ReviewResponseDraft;
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        use eframe::egui::PointerButton;
        use facet_value::Value;
        use jiff::Timestamp;
        use teamy_cancellation::CancellationToken;

        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let log = OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
        let op = "example::Speak";
        let snapshot = TransitiveActionSubspaceSnapshot {
            operation: op.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Write],
            children: Vec::new(),
        };
        let request = OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: BTreeMap::new(),
            pipeline_input: Some(PipelineInputAuthorization {
                shape: "String".to_owned(),
                canonical_value: Some(Value::from("second sentence")),
                value_digest: None,
                bound_field: Some("text".to_owned()),
                resource: None,
                provenance: Default::default(),
            }),
            resources: Vec::new(),
            operation: op.to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: Some(CanonicalOperationArguments::from_json_str(
                r#"{"text":"second sentence"}"#,
            )?),
            presented_arguments: None,
            subspace_snapshot: Some(snapshot.clone()),
            origin: ExecutionOrigin::User,
            scope_context: OperationAuthorizationScopeContext::default()
                .with_notebook_id("nb-1")
                .with_cell_id("cell-1")
                .with_new_cell_run("digest".into()),
            parent_permit: None,
        };
        let permit = OperationAuthorizationPermitDetails {
            pipeline_match: Some(PipelineInputMatch::ExactValueDigest {
                shape: "String".to_owned(),
                value_digest: PipelineInputAuthorization::compute_value_digest(&Value::from(
                    "first sentence",
                )),
            }),
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: op.to_owned(),
            granted_at: Timestamp::now(),
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: snapshot,
            rule_id: None,
            note: Some("pinned-old-sentence".to_owned()),
        };
        log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;

        let draft = ReviewResponseDraft::allow_once(&request)?;
        let tagged = AuthorizationDecisionRequest::execution(request);
        let profile = CommandProfileId::default();
        let ctx = Context::default();

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let draw = |ui: &mut Ui| {
                    AuthorizationReview::inline(
                        ui,
                        &store,
                        &profile,
                        &tagged,
                        AuthorizationDraft::Execution(Box::new(draft.clone())),
                        &scope,
                    )
                };
                let _ = hit(&ctx, "Saved grants", PointerButton::Primary, draw);
                let wait_for = async |needle: &str| {
                    for _ in 0..100 {
                        let mut frame = ctx.run_ui(
                            RawInput {
                                screen_rect: Some(eframe::egui::Rect::from_min_size(
                                    eframe::egui::Pos2::ZERO,
                                    vec2(1024.0, 600.0),
                                )),
                                ..Default::default()
                            },
                            |ui| {
                                draw(ui);
                            },
                        );
                        frame.textures_delta.clear();
                        if rendered_texts(&frame)
                            .iter()
                            .any(|text| text.contains(needle))
                        {
                            return;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                    panic!("Saved grants tab did not display {needle:?}");
                };
                wait_for("decision-log.ndjson").await;
                wait_for("Pipeline input mismatch").await;
                wait_for("Pinned digest (String)").await;
                wait_for("pinned-old-sentence").await;

                // Clicking Revoke transitions the grant to Revoked.
                let _ = hit(&ctx, "Revoke", PointerButton::Primary, draw);
                wait_for("Revoked").await;
                eyre::Ok(())
            })
            .await
    }
}
