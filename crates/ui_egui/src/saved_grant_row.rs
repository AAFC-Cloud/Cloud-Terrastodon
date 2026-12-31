use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::background_load;
use crate::load_state::LoadState;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::saved_grant_cell_renderer::SavedGrantCellRenderer;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::PipelineInputMatch;
use cloud_terrastodon_shell::AgentApprovalStore;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use facet::Facet;
use jiff::Timestamp;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// One recorded authorization permit inspected alongside a live execution review.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
pub(crate) struct SavedGrantRow {
    pub permit_id: Uuid,
    pub active: bool,
    pub action: &'static str,
    pub scope: String,
    pub arguments: &'static str,
    pub input: String,
    pub match_status: &'static str,
    pub uses: String,
    pub note: Option<String>,
    pub scope_detail: String,
    pub input_detail: Option<String>,
    pub resource_grants: usize,
}

impl SavedGrantRow {
    fn key(store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) -> Id {
        Id::new(("check-saved-grants", store.decision_log_path(), snapshot.id))
    }

    fn version_key(store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) -> Id {
        Self::key(store, snapshot).with("version")
    }

    fn revoke_busy_key(store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) -> Id {
        Self::key(store, snapshot).with("revoke-busy")
    }

    fn revoke_error_key(store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) -> Id {
        Self::key(store, snapshot).with("revoke-error")
    }

    pub fn refresh(ui: &Ui, store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) {
        let version_key = Self::version_key(store, snapshot);
        ui.data_mut(|data| {
            let next = data
                .get_temp::<u64>(version_key)
                .unwrap_or(0)
                .wrapping_add(1);
            data.insert_temp(version_key, next);
        });
        background_load::forget::<Vec<Self>>(ui.ctx(), Self::key(store, snapshot));
    }

    pub fn is_revoking(
        ui: &Ui,
        store: &AgentApprovalStore,
        snapshot: &AuthorizationSnapshot,
    ) -> bool {
        ui.data(|data| {
            data.get_temp::<bool>(Self::revoke_busy_key(store, snapshot))
                .unwrap_or(false)
        })
    }

    pub fn show_revoke_status(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        snapshot: &AuthorizationSnapshot,
    ) {
        if Self::is_revoking(ui, store, snapshot) {
            ui.weak("Revoking saved grant…");
        }
        if let Some(error) =
            ui.data(|data| data.get_temp::<String>(Self::revoke_error_key(store, snapshot)))
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    pub fn revoke(
        ui: &Ui,
        store: &AgentApprovalStore,
        snapshot: &AuthorizationSnapshot,
        permit_id: Uuid,
    ) {
        let busy_key = Self::revoke_busy_key(store, snapshot);
        let error_key = Self::revoke_error_key(store, snapshot);
        let version_key = Self::version_key(store, snapshot);
        let path = store.decision_log_path();
        let ctx = ui.ctx().clone();
        ctx.data_mut(|data| {
            data.insert_temp(busy_key, true);
            data.remove::<String>(error_key);
        });
        tokio::task::spawn_blocking(move || {
            let result = OperationAuthorizationDecisionLog::open_shared(path).and_then(|log| {
                log.revoke_permit(
                    permit_id,
                    Timestamp::now(),
                    Some("Revoked from authorization review".to_owned()),
                )
            });
            ctx.data_mut(|data| {
                data.remove::<bool>(busy_key);
                match result {
                    Ok(()) => {
                        let next = data
                            .get_temp::<u64>(version_key)
                            .unwrap_or(0)
                            .wrapping_add(1);
                        data.insert_temp(version_key, next);
                    }
                    Err(error) => {
                        data.insert_temp(
                            error_key,
                            format!("Cannot revoke saved grant · {error:#}"),
                        );
                    }
                }
            });
            ctx.request_repaint();
        });
    }

    pub fn load(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        snapshot: &AuthorizationSnapshot,
    ) -> Option<Arc<Vec<Self>>> {
        let Some(AuthorizationDecisionRequest::Execution(exec)) = snapshot.request.as_deref()
        else {
            return None;
        };
        let request = exec.clone();
        let path = store.decision_log_path();
        let version = ui.data(|data| {
            data.get_temp::<u64>(Self::version_key(store, snapshot))
                .unwrap_or(0)
        });
        match background_load::load_with_activity(
            ui,
            Self::key(store, snapshot),
            version,
            Duration::from_secs(2),
            None,
            move |_| {
                let log = OperationAuthorizationDecisionLog::open_shared(path)?;
                let rows = Self::collect(&log, &request, Timestamp::now())?;
                Ok(Arc::new(rows))
            },
        ) {
            Ok(LoadState::Ready(rows) | LoadState::Refreshing(rows)) => Some(rows),
            Ok(LoadState::Loading) => {
                ui.weak("Loading saved grants…");
                None
            }
            Err(error) => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Cannot load saved grants · {error:#}"),
                );
                None
            }
        }
    }

    /// Collect recorded permits for `request.operation` from `log` and explain why each
    /// permit matches or fails to match `request` at `now`.
    pub fn collect(
        log: &OperationAuthorizationDecisionLog,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> Result<Vec<Self>> {
        let history = log.history_for_operation(&request.operation)?;
        let mut active_by_scope: HashMap<OperationAuthorizationScope, HashSet<Uuid>> =
            HashMap::new();
        let mut rows = Vec::new();
        for decision in history {
            let OperationAuthorizationDecisionResponse::Permit(permit) = decision else {
                continue;
            };
            let usage_count = log.usage_count(permit.permit_id)?;
            let expired = permit.is_expired_at(now)?;
            let exhausted = permit.max_uses.is_some_and(|limit| usage_count >= limit);
            let revoked = if !expired && !exhausted {
                let active_ids = match active_by_scope.entry(permit.scope.clone()) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let context = Self::scope_context_for(&permit.scope);
                        let ids = log
                            .active_permits_for_scope(&context, now)?
                            .into_iter()
                            .map(|(active_permit, _)| active_permit.permit_id)
                            .collect();
                        entry.insert(ids)
                    }
                };
                !active_ids.contains(&permit.permit_id)
            } else {
                false
            };
            let active = !revoked && !expired && !exhausted;
            let match_status = Self::classify_match(&permit, request, revoked, expired, exhausted);
            let granted_at = permit.granted_at;
            rows.push((
                granted_at,
                Self::from_permit(&permit, usage_count, active, match_status),
            ));
        }
        rows.sort_by_key(|(granted_at, row)| {
            (
                !row.active,
                row.match_status != "Matches",
                Reverse(*granted_at),
            )
        });
        Ok(rows.into_iter().map(|(_, row)| row).collect())
    }

    pub fn table(
        ui: &mut Ui,
        rows: &[Self],
        revoking: bool,
        revoke: &mut Option<Uuid>,
    ) -> Option<PortalTabOpen> {
        let columns = [
            ReflectedTableColumn::new("Scope", "scope")
                .with_width(150.0)
                .groupable(),
            ReflectedTableColumn::new("Arguments", "arguments")
                .with_width(120.0)
                .groupable(),
            ReflectedTableColumn::new("Input", "input")
                .with_width(155.0)
                .groupable(),
            ReflectedTableColumn::new("Match", "match_status")
                .with_width(160.0)
                .groupable(),
            ReflectedTableColumn::new("Uses", "uses").with_width(96.0),
            ReflectedTableColumn::new("Action", "action").with_width(96.0),
            ReflectedTableColumn::new("Note", "note").with_width(180.0),
        ];
        let mut renderer = SavedGrantCellRenderer {
            revoke: None,
            revoking,
        };
        let open = ReflectedTable::new("saved-grants-table", &columns)
            .initially_unsorted()
            .without_selection()
            .with_result_count()
            .with_search_hint("Search scope, arguments, input, or match status")
            .with_object_inspector()
            .show_explorable_with_cells(
                ui,
                rows,
                |row| Id::new(row.permit_id),
                &mut HashMap::new(),
                &mut renderer,
            );
        if let Some(permit_id) = renderer.revoke {
            *revoke = Some(permit_id);
        }
        open
    }

    fn from_permit(
        permit: &OperationAuthorizationPermitDetails,
        usage_count: u64,
        active: bool,
        match_status: &'static str,
    ) -> Self {
        let scope = match permit.scope.principal() {
            Some(origin) => format!("{} ({})", permit.scope.tier_label(), origin.label()),
            None => permit.scope.tier_label().to_owned(),
        };
        let arguments = match &permit.argument_match {
            OperationAuthorizationArgumentMatch::AnyArguments => "Any arguments",
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(_) => "Exact arguments",
            OperationAuthorizationArgumentMatch::Fields(_)
            | OperationAuthorizationArgumentMatch::StringField { .. } => "Selected fields",
            OperationAuthorizationArgumentMatch::ExceptFields { .. } => "Except selected fields",
            OperationAuthorizationArgumentMatch::CallerRelative { .. } => "Caller-relative",
            OperationAuthorizationArgumentMatch::Redacted { .. } => "Protected arguments",
        };
        let (input, input_detail) = match &permit.pipeline_match {
            None => ("Any".to_owned(), None),
            Some(PipelineInputMatch::AnyInput) => ("Any input".to_owned(), None),
            Some(PipelineInputMatch::ExactShape(shape)) => {
                (format!("Pinned shape ({shape})"), Some(shape.clone()))
            }
            Some(PipelineInputMatch::ExactValueDigest {
                shape,
                value_digest,
            }) => (
                format!("Pinned digest ({shape})"),
                Some(format!("{shape} · {value_digest}")),
            ),
            Some(PipelineInputMatch::ResourceIdentity { kind, id }) => {
                (format!("Pinned {kind:?}"), Some(format!("{kind:?} {id}")))
            }
        };
        let uses = match permit.max_uses {
            Some(limit) => format!("{usage_count} / {limit}"),
            None => usage_count.to_string(),
        };
        Self {
            permit_id: permit.permit_id,
            active,
            action: if active { "Revoke" } else { "—" },
            scope,
            arguments,
            input,
            match_status,
            uses,
            note: permit.note.clone(),
            scope_detail: permit.scope.to_string(),
            input_detail,
            resource_grants: permit.resource_grants.len(),
        }
    }

    fn classify_match(
        permit: &OperationAuthorizationPermitDetails,
        request: &OperationAuthorizationDecisionRequest,
        revoked: bool,
        expired: bool,
        exhausted: bool,
    ) -> &'static str {
        if revoked {
            return "Revoked";
        }
        if expired {
            return "Expired";
        }
        if exhausted {
            return "Exhausted";
        }
        let caller = request.effective_caller();
        let scope_matches = !(caller.chat_id().is_some()
            && permit.scope.principal() == Some(ExecutionOrigin::User)
            && !matches!(permit.scope, OperationAuthorizationScope::Attempt { .. }))
            && !matches!(
                &permit.scope,
                OperationAuthorizationScope::Attempt { caller: bound, .. }
                    if bound != &caller || permit.max_uses != Some(1)
            )
            && permit
                .scope
                .matches_for_caller(&caller, &request.scope_context);
        if !scope_matches {
            return "Scope mismatch";
        }
        if !permit.argument_match.matches(request) {
            return "Argument mismatch";
        }
        if !permit
            .pipeline_match
            .as_ref()
            .is_none_or(|matcher| matcher.matches(request.pipeline_input.as_ref()))
        {
            return "Pipeline input mismatch";
        }
        if let Some(actual) = &request.subspace_snapshot
            && permit.covers_snapshot(actual).is_err()
        {
            return "Snapshot drift";
        }
        if request.unowned_resources().any(|resource| {
            !permit
                .resource_grants
                .iter()
                .any(|grant| grant.covers(resource))
        }) {
            return "Missing resource grant";
        }
        if request.subspace_snapshot.is_none() {
            return "Snapshot drift";
        }
        "Matches"
    }

    fn scope_context_for(
        scope: &OperationAuthorizationScope,
    ) -> OperationAuthorizationScopeContext {
        match scope {
            OperationAuthorizationScope::Global
            | OperationAuthorizationScope::GlobalForOrigin(_)
            | OperationAuthorizationScope::Session(_) => {
                OperationAuthorizationScopeContext::default()
            }
            OperationAuthorizationScope::AllNotebooks(_) => {
                OperationAuthorizationScopeContext::default().with_notebook_id("_")
            }
            OperationAuthorizationScope::Notebook { notebook_id, .. }
            | OperationAuthorizationScope::Thread(notebook_id) => {
                OperationAuthorizationScopeContext::default().with_notebook_id(notebook_id)
            }
            OperationAuthorizationScope::Cell {
                notebook_id,
                cell_id,
                expression_digest,
                ..
            } => OperationAuthorizationScopeContext {
                notebook_id: Some(notebook_id.clone()),
                cell_id: Some(cell_id.clone()),
                expression_digest: expression_digest.clone(),
                ..Default::default()
            },
            OperationAuthorizationScope::CellRun {
                notebook_id,
                cell_id,
                run_id,
                ..
            } => OperationAuthorizationScopeContext {
                notebook_id: Some(notebook_id.clone()),
                cell_id: Some(cell_id.clone()),
                cell_run_id: Some(run_id.clone()),
                ..Default::default()
            },
            OperationAuthorizationScope::Turn(id) => {
                OperationAuthorizationScopeContext::default().with_turn_id(id)
            }
            OperationAuthorizationScope::ToolCall(id) => {
                OperationAuthorizationScopeContext::default().with_tool_call_id(id)
            }
            OperationAuthorizationScope::Attempt { id, .. } => OperationAuthorizationScopeContext {
                attempt_id: Some(*id),
                ..Default::default()
            },
        }
    }
}
