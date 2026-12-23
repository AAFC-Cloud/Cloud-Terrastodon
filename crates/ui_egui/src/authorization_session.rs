use crate::authorization_draft::AuthorizationDraft;
use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleCheckId;
use cloud_terrastodon_shell::RuleHistory;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::RuleHistoryObserver;
use eframe::egui::Context;
use eframe::egui::Id;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

/// Bounded, window-local inspection data. The observer captures the source
/// tab before dispatch, so switching tabs cannot change attribution.
#[derive(Clone, Default)]
pub(crate) struct AuthorizationSession {
    tab: Option<PortalTabId>,
    checks: Arc<Mutex<VecDeque<AuthorizationSnapshot>>>,
}

impl fmt::Debug for AuthorizationSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorizationSession")
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}

impl AuthorizationSession {
    pub fn for_store(ctx: &Context, store: &AgentApprovalStore) -> Self {
        let key = Id::new(("authorization-session", store.decision_log_path()));
        ctx.data_mut(|data| Self {
            tab: data.get_temp(PortalNavigationDrag::rendering_tab_id()),
            checks: data
                .get_temp_mut_or_default::<Arc<Mutex<VecDeque<AuthorizationSnapshot>>>>(key)
                .clone(),
        })
    }

    pub fn observe(ctx: &Context, store: AgentApprovalStore) -> AgentApprovalStore {
        let session = Self::for_store(ctx, &store);
        store.with_history_observer(Arc::new(session))
    }

    fn checks(&self) -> MutexGuard<'_, VecDeque<AuthorizationSnapshot>> {
        self.checks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub fn get(&self, id: RuleCheckId) -> Option<AuthorizationSnapshot> {
        self.checks()
            .iter()
            .rev()
            .find(|check| check.id == id)
            .cloned()
    }

    pub fn origins(&self) -> HashMap<RuleCheckId, PortalTabId> {
        self.checks()
            .iter()
            .filter_map(|s| Some((s.id, s.tab?)))
            .collect()
    }

    pub fn review(
        &self,
        id: Option<RuleCheckId>,
        profile: &CommandProfileId,
        request: &AuthorizationDecisionRequest,
        draft: AuthorizationDraft,
    ) -> Option<AuthorizationSnapshot> {
        if request.has_hidden_inputs() {
            return None;
        }
        let phase = draft.phase();
        let mut checks = self.checks();
        let existing = checks.iter_mut().rev().find(|snapshot| {
            (id == Some(snapshot.id)
                || (id.is_none() && snapshot.recorded.is_some() && snapshot.draft.is_none()))
                && snapshot.matches(profile, phase, request)
        });
        if let Some(snapshot) = existing {
            if snapshot.draft.as_deref() != Some(&draft) {
                snapshot.draft = Some(Arc::new(draft));
                snapshot.draft_revision += 1;
            }
            return Some(snapshot.clone());
        }
        // A pending chat may have been created by another process or before
        // this window opened. Do not guess a source tab or recorded decision.
        let snapshot = AuthorizationSnapshot {
            id: RuleCheckId::new(),
            tab: None,
            profile: profile.clone(),
            phase,
            recorded: None,
            request: Some(Arc::new(request.clone())),
            draft: Some(Arc::new(draft)),
            draft_revision: 1,
        };
        Self::append(&mut checks, snapshot.clone());
        Some(snapshot)
    }

    fn append(checks: &mut VecDeque<AuthorizationSnapshot>, snapshot: AuthorizationSnapshot) {
        if checks.len() >= RuleHistory::LIMIT {
            checks.pop_front();
        }
        checks.push_back(snapshot);
    }
}

impl RuleHistoryObserver for AuthorizationSession {
    fn checked(&self, entry: &RuleHistoryEntry, request: Option<&AuthorizationDecisionRequest>) {
        let snapshot = AuthorizationSnapshot::recorded(entry, self.tab, request);
        Self::append(&mut self.checks(), snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authorization_request_view::AuthorizationRequestView;
    use crate::authorization_review::AuthorizationReview;
    use crate::portal_tab_open::PortalTabOpen;
    use crate::registry_view::tests::hit;
    use crate::review_response_draft_editor::ReviewResponseDraftEditor;
    use cloud_terrastodon_execution::DisclosurePolicy;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::FieldProvenancePath;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::ValueProvenance;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::NotebookCellId;
    use cloud_terrastodon_shell::NotebookId;
    use cloud_terrastodon_shell::SafetyRuleTemplate;
    use cloud_terrastodon_shell::SafetyRuleTemplateArgs;
    use eframe::egui::PointerButton;
    use eframe::egui::Shape;
    use eyre::Result;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn pending_help_opens_its_actual_check_keeps_the_last_draft_and_never_submits_it()
    -> Result<()> {
        let ctx = Context::default();
        let dir = tempfile::tempdir()?;
        ctx.data_mut(|data| {
            data.insert_temp(PortalNavigationDrag::rendering_tab_id(), PortalTabId(7))
        });
        let store = AuthorizationSession::observe(&ctx, AgentApprovalStore::new(dir.path().into()));
        let id = CommandProfileId::base();
        let proposal = store.propose_rule(
            &id,
            Some(&"human-reads".parse()?),
            SafetyRuleTemplateArgs {
                template: SafetyRuleTemplate::HumanReads,
                account: None,
                tenant: None,
            }
            .expression()?,
            None,
        )?;
        let profile = store.load()?.profile(&id)?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let mut request = "help"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&Default::default())?
            .unwrap()[0]
            .to_decision_request(
                ExecutionOrigin::User,
                OperationAuthorizationScopeContext::default()
                    .with_surface(ExpressionSurface::NotebookCell)
                    .with_notebook_id(NotebookId::new().to_string())
                    .with_cell_id(NotebookCellId::new().to_string())
                    .with_new_cell_run("private test digest".into()),
            );
        let mut editor = ReviewResponseDraftEditor::new(&request)?;
        ctx.data_mut(|data| {
            data.insert_temp(PortalNavigationDrag::rendering_tab_id(), PortalTabId(8))
        });
        CancellationToken::new()
            .with_async_scope(async |scope| {
                profile.review_notebook(
                    &request,
                    &log,
                    &store.history(),
                    Timestamp::now(),
                    &scope,
                )?;
                let session = AuthorizationSession::for_store(&ctx, &store);
                let check = store.history().recent(None)?.remove(0);
                assert_eq!(
                    session.origins().get(&check.check_id),
                    Some(&PortalTabId(7))
                );
                let tagged_request = AuthorizationDecisionRequest::execution(request.clone());
                let draw = |ui: &mut eframe::egui::Ui| {
                    AuthorizationReview::inline(
                        ui,
                        &store,
                        &id,
                        &tagged_request,
                        AuthorizationDraft::Execution(Box::new(editor.draft())),
                        &scope,
                    )
                };
                let opened = hit(&ctx, "Open request", PointerButton::Middle, draw);
                assert_eq!(
                    opened,
                    Some(PortalTabOpen::Background(
                        AuthorizationRequestView::Overview.target(check.check_id)
                    ))
                );
                let snapshot = session.get(check.check_id).unwrap();
                assert_eq!(snapshot.request.as_deref(), Some(&tagged_request));
                assert!(snapshot.draft.is_some());
                let wait_for_summary = async |message: &str| {
                    for _ in 0..100 {
                        let mut frame = ctx.run_ui(Default::default(), |ui| {
                            draw(ui);
                        });
                        frame.textures_delta.clear();
                        if frame.shapes.iter().any(|s| {
                            matches!(&s.shape, Shape::Text(t) if t.galley.text().contains(message))
                        }) {
                            return;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                    panic!("Review did not show {message}");
                };
                wait_for_summary("would permit execution if enabled").await;
                let opened = hit(&ctx, proposal.id.as_str(), PointerButton::Primary, draw);
                assert_eq!(
                    opened,
                    Some(PortalTabOpen::Current(
                        crate::portal_tab_target::PortalTabTarget::RuleProfile {
                            profile: id.clone(),
                            rule: Some(proposal.id.clone()),
                        }
                    ))
                );
                store.review_profile_rule(&id, &proposal.id, proposal.current.revision, true)?;
                wait_for_summary("Current matches differ from the recorded check").await;
                for label in ["Request", "JSON", "Response draft", "JSON"] {
                    assert!(hit(&ctx, label, PointerButton::Primary, draw).is_none());
                }
                editor.is_permit = false;
                editor.deny.reason = "private reviewer note".into();
                let changed = AuthorizationDraft::Execution(Box::new(editor.draft()));
                let mut frame = ctx.run_ui(Default::default(), |ui| {
                    AuthorizationReview::inline(
                        ui,
                        &store,
                        &id,
                        &tagged_request,
                        changed.clone(),
                        &scope,
                    );
                });
                frame.textures_delta.clear();
                assert!(frame.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text().contains("private reviewer note"))),
                    "The JSON preview must invalidate when the original form changes");
                let updated = session.get(check.check_id).unwrap();
                assert!(updated.draft.as_deref() == Some(&changed));
                assert!(updated.draft_revision > snapshot.draft_revision);
                assert_eq!(log.revision(), 0);
                let reopened = AuthorizationSession::for_store(&Context::default(), &store);
                assert!(reopened.get(check.check_id).is_none());
                let saved = store.history().recent(None)?;
                assert_eq!(saved, vec![check]);
                let metadata = facet_json::to_string(&saved)?;
                assert!(!metadata.contains("private"));
                request.argument_provenance.insert(
                    FieldProvenancePath::new("secret")?,
                    ValueProvenance {
                        disclosure: DisclosurePolicy::Hidden,
                        ..Default::default()
                    },
                );
                profile.review_notebook(
                    &request,
                    &log,
                    &store.history(),
                    Timestamp::now(),
                    &scope,
                )?;
                let hidden = &store.history().recent(None)?[0];
                assert!(session.get(hidden.check_id).unwrap().request.is_none());
                assert!(
                    session
                        .review(
                            None,
                            &id,
                            &AuthorizationDecisionRequest::execution(request.clone()),
                            changed,
                        )
                        .is_none()
                );
                eyre::Ok(())
            })
            .await
    }
}
