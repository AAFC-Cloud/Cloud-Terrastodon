use crate::notebook_permissions_sort::NotebookPermissionsSort;
use crate::notebook_permissions_sort_column::NotebookPermissionsSortColumn;
use cloud_terrastodon_azure::uuid::Uuid;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::PermitResponseDraft;
use cloud_terrastodon_execution::PipelineInputMatch;
use cloud_terrastodon_execution::ResourceKind;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellContext;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::ReviewSubmission;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
use std::cmp::Ordering;
use std::collections::HashMap;
use teamy_cancellation::CancellationScope;

/// One row in a Notebook's Permissions blade summarizing effective access per operation and principal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NotebookPermissionsRow {
    pub operation: String,
    pub command_name: String,
    pub display_name: String,
    pub description: String,
    pub is_write: bool,
    pub effect_label: &'static str,
    pub principal: ExecutionOrigin,
    pub granted: bool,
    pub denied: bool,
    pub status_label: &'static str,
    pub source_label: String,
    pub permit_id: Option<Uuid>,
    pub uses: u64,
    pub subspace_snapshot: TransitiveActionSubspaceSnapshot,
}

fn grant_source(permit: &OperationAuthorizationPermitDetails) -> String {
    use OperationAuthorizationArgumentMatch as Arguments;
    let constraint = match &permit.argument_match {
        Arguments::AnyArguments => "Any arguments",
        Arguments::StructurallyEquivalent(_) => "Equivalent arguments",
        Arguments::Fields(_) | Arguments::StringField { .. } => "Selected fields",
        Arguments::ExceptFields { .. } => "Except selected fields",
        Arguments::CallerRelative { .. } => "Caller-relative arguments",
        Arguments::Redacted { .. } => "Protected arguments",
    };
    let mut parts = vec![
        "Grant".to_owned(),
        permit.scope.tier_label().to_owned(),
        constraint.to_owned(),
    ];
    if let Some(pipeline_match) = &permit.pipeline_match {
        let label = match pipeline_match {
            PipelineInputMatch::AnyInput => "Any pipeline input".to_owned(),
            PipelineInputMatch::ExactShape(shape) => format!("Pinned shape ({shape})"),
            PipelineInputMatch::ExactValueDigest { shape, .. } => {
                format!("Pinned input ({shape})")
            }
            PipelineInputMatch::ResourceIdentity { kind, .. } => match kind {
                ResourceKind::LiveStreamHandle => "Pinned stream".to_owned(),
                ResourceKind::LiveFileHandle => "Pinned file".to_owned(),
                ResourceKind::LivePlaybackHandle => "Pinned playback".to_owned(),
                other => format!("Pinned {other:?}"),
            },
        };
        parts.push(label);
    }
    match permit.resource_grants.len() {
        0 => {}
        1 => parts.push("1 resource".to_owned()),
        count => parts.push(format!("{count} resources")),
    }
    if let OperationAuthorizationScope::Cell { cell_id, .. }
    | OperationAuthorizationScope::CellRun { cell_id, .. } = &permit.scope
    {
        parts.push(cell_id.clone());
    }
    parts.join(" · ")
}

impl NotebookPermissionsRow {
    /// Build effective permission rows across registered notebook commands for both
    /// `Human` (`ExecutionOrigin::User`) and `Agent` (`ExecutionOrigin::Agent`), plus
    /// any active Notebook-scoped permit/deny entries in `decision_log`.
    pub fn build_rows(
        notebook_id: NotebookId,
        human_profile: &CommandProfile,
        agent_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        now: Timestamp,
        scope: &CancellationScope,
    ) -> Result<Vec<Self>> {
        let notebook_id_str = notebook_id.to_string();
        let active_decisions = decision_log
            .active_decisions_for_notebook(&notebook_id_str, now)
            .wrap_err("Could not read notebook permissions")?;

        // Map (canonical operation, principal) -> most recent active decision + uses.
        let mut active_by_key: HashMap<
            (String, ExecutionOrigin),
            (OperationAuthorizationDecisionResponse, u64),
        > = HashMap::new();
        let mut additional = Vec::new();
        for (response, uses) in active_decisions {
            let (operation, principal) = match &response {
                OperationAuthorizationDecisionResponse::Permit(permit) => (
                    permit.operation.clone(),
                    permit.scope.principal().unwrap_or(ExecutionOrigin::Agent),
                ),
                OperationAuthorizationDecisionResponse::Deny(deny) => (
                    deny.operation.clone(),
                    deny.scope.principal().unwrap_or(ExecutionOrigin::Agent),
                ),
            };
            match active_by_key.entry((operation, principal)) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert((response, uses));
                }
                std::collections::hash_map::Entry::Occupied(entry) => {
                    additional.push((entry.key().clone(), (response, uses)));
                }
            }
        }

        let scope_context = OperationAuthorizationScopeContext::default()
            .with_notebook_id(&notebook_id_str)
            .with_thread_id(&notebook_id_str);
        let commands =
            AgentShellCommand::catalogue_for_context(&CloudTerrastodonShellContext::notebook())
                .wrap_err("Could not load notebook commands")?;

        let mut rows = Vec::with_capacity(commands.len() * 2);
        for command in commands
            .into_iter()
            .filter(|command| !command.name.starts_with("tool-result "))
        {
            let operation = command.canonical_operation_name();
            let registered = RegisteredOperation::for_shape(command.registration.shape)?;
            let subspace_snapshot = registered
                .map(|registered| registered.expand_snapshot(0))
                .transpose()?
                .unwrap_or_else(|| TransitiveActionSubspaceSnapshot {
                    operation: operation.clone(),
                    subspace: "default".to_owned(),
                    direct_effects: command.registration.effects().collect(),
                    children: Vec::new(),
                });
            let has_non_read_effect = registered
                .map(RegisteredOperation::possible_effects)
                .transpose()?
                .map_or(!command.is_read_only(), |effects| {
                    effects.iter().any(|effect| *effect != Effect::Read)
                });
            let is_write = has_non_read_effect || !subspace_snapshot.is_read_only();
            let effect_label = if is_write { "Write" } else { "Read" };
            let display_name = command.display_name();

            for (principal, profile) in [
                (ExecutionOrigin::User, human_profile),
                (ExecutionOrigin::Agent, agent_profile),
            ] {
                let active_decision = active_by_key.remove(&(operation.clone(), principal));
                let request = OperationAuthorizationDecisionRequest {
                    caller: Some(CallerPrincipal::from_scope(principal, &scope_context)),
                    argument_provenance: Default::default(),
                    pipeline_input: None,
                    resources: Vec::new(),
                    operation: operation.clone(),
                    argument_shapes: Vec::new(),
                    canonical_arguments: None,
                    presented_arguments: None,
                    subspace_snapshot: Some(subspace_snapshot.clone()),
                    origin: principal,
                    scope_context: scope_context.clone(),
                    parent_permit: None,
                };
                let (granted, denied, status_label, source_label, permit_id, uses) =
                    if let Some((response, uses)) = active_decision {
                        match response {
                            OperationAuthorizationDecisionResponse::Permit(permit) => (
                                true,
                                false,
                                "Granted",
                                grant_source(&permit),
                                Some(permit.permit_id),
                                uses,
                            ),
                            OperationAuthorizationDecisionResponse::Deny(deny) => (
                                false,
                                true,
                                "Denied",
                                format!("Deny · {}", deny.scope.tier_label()),
                                None,
                                0,
                            ),
                        }
                    } else {
                        match profile
                            .evaluate_sync(&request, &[], Some(decision_log), now, scope)
                            .wrap_err_with(|| {
                                format!("Could not evaluate {operation} for {}", profile.id)
                            })? {
                            OperationAuthorizationDecision::Permit(permit) => {
                                let detail = permit.rule_id.as_deref().unwrap_or("profile rule");
                                (
                                    true,
                                    false,
                                    "Granted",
                                    format!("Profile preview · {} ({detail})", profile.id),
                                    None,
                                    0,
                                )
                            }
                            OperationAuthorizationDecision::Deny(deny) => {
                                let detail = deny.rule_id.as_deref().unwrap_or("policy");
                                (
                                    false,
                                    true,
                                    "Denied",
                                    format!("Profile preview · {} ({detail})", profile.id),
                                    None,
                                    0,
                                )
                            }
                            OperationAuthorizationDecision::Ask(_)
                            | OperationAuthorizationDecision::Abstain => (
                                false,
                                false,
                                "Ask",
                                format!("Profile preview · {}", profile.id),
                                None,
                                0,
                            ),
                        }
                    };

                rows.push(Self {
                    operation: operation.clone(),
                    command_name: command.name.clone(),
                    display_name: display_name.clone(),
                    description: command.description.clone(),
                    is_write,
                    effect_label,
                    principal,
                    granted,
                    denied,
                    status_label,
                    source_label,
                    permit_id,
                    uses,
                    subspace_snapshot: subspace_snapshot.clone(),
                });
            }
        }

        // Keep every grant independently revocable, including those issued to
        // different cells or arguments of the same operation.
        for ((operation, principal), (response, uses)) in
            active_by_key.into_iter().chain(additional)
        {
            match response {
                OperationAuthorizationDecisionResponse::Permit(permit) => {
                    let is_write = !permit.approved_subspace_snapshot.is_read_only();
                    rows.push(Self {
                        command_name: operation.clone(),
                        display_name: operation.clone(),
                        description: permit
                            .note
                            .clone()
                            .unwrap_or_else(|| "Active persisted permit".to_owned()),
                        is_write,
                        effect_label: if is_write { "Write" } else { "Read" },
                        principal,
                        granted: true,
                        denied: false,
                        status_label: "Granted",
                        source_label: grant_source(&permit),
                        permit_id: Some(permit.permit_id),
                        uses,
                        subspace_snapshot: permit.approved_subspace_snapshot.clone(),
                        operation,
                    });
                }
                OperationAuthorizationDecisionResponse::Deny(deny) => {
                    rows.push(Self {
                        command_name: operation.clone(),
                        display_name: operation.clone(),
                        description: deny.reason.clone(),
                        is_write: true,
                        effect_label: "Write",
                        principal,
                        granted: false,
                        denied: true,
                        status_label: "Denied",
                        source_label: format!("Deny · {}", deny.scope.tier_label()),
                        permit_id: None,
                        uses: 0,
                        subspace_snapshot: TransitiveActionSubspaceSnapshot {
                            operation: operation.clone(),
                            subspace: "default".to_owned(),
                            direct_effects: Vec::new(),
                            children: Vec::new(),
                        },
                        operation,
                    });
                }
            }
        }

        Ok(rows)
    }

    /// Grant this row's operation for its principal scoped to `notebook_id`.
    pub fn grant_in_notebook(
        &self,
        decision_log: &OperationAuthorizationDecisionLog,
        notebook_id: NotebookId,
    ) -> Result<()> {
        let scope_context =
            OperationAuthorizationScopeContext::default().with_notebook_id(notebook_id.to_string());
        let request = OperationAuthorizationDecisionRequest {
            caller: Some(CallerPrincipal::from_scope(self.principal, &scope_context)),
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: vec![],
            operation: self.operation.clone(),
            argument_shapes: vec![],
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: Some(self.subspace_snapshot.clone()),
            origin: self.principal,
            scope_context,
            parent_permit: None,
        };
        let permit = PermitResponseDraft {
            pipeline_match: None,
            resource_grants: vec![],
            output_disclosure: Default::default(),
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::Notebook {
                notebook_id: notebook_id.to_string(),
                origin: self.principal,
            },
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,

            note: Some(format!(
                "Granted in Notebook Permissions blade for {} ({})",
                self.principal.label(),
                self.command_name
            )),
        };
        let mut submission = ReviewSubmission::notebook();
        submission.answer(
            0,
            &request,
            ReviewResponseDraft::Permit(permit),
            vec![],
            None,
        )?;
        submission.submit(decision_log, None)
    }

    /// Compare two rows under `sort`.
    ///
    /// Default (`Effect`, ascending) intentionally surfaces **Granted Write** permissions
    /// at the very top so the reviewer immediately sees every write authority enabled for
    /// this Notebook before ungranted Writes and Read operations.
    pub fn compare(&self, other: &Self, sort: NotebookPermissionsSort) -> Ordering {
        let primary = match sort.column {
            NotebookPermissionsSortColumn::Effect => {
                Self::effect_priority(self).cmp(&Self::effect_priority(other))
            }
            NotebookPermissionsSortColumn::Granted => Self::status_priority(self)
                .cmp(&Self::status_priority(other))
                .then_with(|| other.is_write.cmp(&self.is_write)),
            NotebookPermissionsSortColumn::Principal => {
                self.principal.label().cmp(other.principal.label())
            }
            NotebookPermissionsSortColumn::Source => self.source_label.cmp(&other.source_label),
            NotebookPermissionsSortColumn::Command => self.display_name.cmp(&other.display_name),
        };
        let directed = if sort.ascending {
            primary
        } else {
            primary.reverse()
        };
        directed
            .then_with(|| self.display_name.cmp(&other.display_name))
            .then_with(|| self.principal.label().cmp(other.principal.label()))
    }

    /// Sort rows according to `sort`.
    #[cfg(test)]
    pub fn sort_rows(rows: &mut [Self], sort: NotebookPermissionsSort) {
        rows.sort_by(|left, right| left.compare(right, sort));
    }

    fn effect_priority(row: &Self) -> u8 {
        match (row.is_write, row.granted, row.denied) {
            (true, true, _) => 0,
            (true, false, true) => 1,
            (true, false, false) => 2,
            (false, true, _) => 3,
            (false, false, true) => 4,
            (false, false, false) => 5,
        }
    }

    fn status_priority(row: &Self) -> u8 {
        if row.granted {
            0
        } else if row.denied {
            1
        } else {
            2
        }
    }

    /// Count active persisted Write permits scoped to `notebook_id` (across Human and Agent)
    /// for the `PortalPage::Notebooks` overview table.
    pub fn count_active_write_grants(
        notebook_id: NotebookId,
        decision_log: &OperationAuthorizationDecisionLog,
        now: Timestamp,
    ) -> Result<(usize, Option<Timestamp>)> {
        let mut count = 0;
        let mut next_expiry = None;
        for (decision, _) in
            decision_log.active_decisions_for_notebook(&notebook_id.to_string(), now)?
        {
            if let OperationAuthorizationDecisionResponse::Permit(permit) = decision
                && !permit.approved_subspace_snapshot.is_read_only()
            {
                count += 1;
                if let Some(expiry) = permit.expires_at()? {
                    next_expiry =
                        Some(next_expiry.map_or(expiry, |current: Timestamp| current.min(expiry)));
                }
            }
        }
        Ok((count, next_expiry))
    }

    pub fn sort_indicator(
        sort: NotebookPermissionsSort,
        column: NotebookPermissionsSortColumn,
    ) -> &'static str {
        if sort.column != column {
            ""
        } else if sort.ascending {
            " ▲"
        } else {
            " ▼"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookPermissionsRow;
    use crate::notebook_permissions_sort::NotebookPermissionsSort;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_shell::CommandProfile;
    use cloud_terrastodon_shell::NotebookId;
    use eyre::Result;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn default_sort_surfaces_granted_writes_first_and_keeps_principals_separate() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let notebook_id = NotebookId::new();
            let human_profile = CommandProfile::default();
            let agent_profile = CommandProfile::default();
            let decision_log = OperationAuthorizationDecisionLog::in_memory();
            let now = Timestamp::now();

            let initial_rows = NotebookPermissionsRow::build_rows(
                notebook_id,
                &human_profile,
                &agent_profile,
                &decision_log,
                now,
                &scope,
            )?;
            // Locate a Human write row that currently requires asking (e.g. a non-core write command).
            let target_human_write = initial_rows
                .iter()
                .find(|row| {
                    row.is_write
                        && row.principal == ExecutionOrigin::User
                        && !row.granted
                        && !row.denied
                })
                .cloned()
                .expect("expected at least one Ask-by-default Human write operation");

            target_human_write.grant_in_notebook(&decision_log, notebook_id)?;
            assert_eq!(
                NotebookPermissionsRow::count_active_write_grants(notebook_id, &decision_log, now)?
                    .0,
                1
            );

            let mut rows = NotebookPermissionsRow::build_rows(
                notebook_id,
                &human_profile,
                &agent_profile,
                &decision_log,
                now,
                &scope,
            )?;
            NotebookPermissionsRow::sort_rows(&mut rows, NotebookPermissionsSort::default());

            // Default sort places Granted Write rows at the very top of the table.
            assert!(rows[0].is_write && rows[0].granted);
            let granted_human = rows
                .iter()
                .find(|row| {
                    row.operation == target_human_write.operation
                        && row.principal == ExecutionOrigin::User
                })
                .expect("granted human row missing");
            assert!(granted_human.granted);
            let permit_id = granted_human
                .permit_id
                .expect("notebook grant should expose revocable permit_id");

            // The Agent row for the exact same write operation must stay separate (not granted).
            let matching_agent = rows
                .iter()
                .find(|row| {
                    row.operation == target_human_write.operation
                        && row.principal == ExecutionOrigin::Agent
                })
                .expect("matching agent row missing");
            assert!(
                !matching_agent.granted,
                "Human Notebook write grant must never bleed onto the Agent principal"
            );

            // Revoking the permit removes it from active write grants immediately.
            decision_log.revoke_permit(permit_id, now, Some("test revoke".to_owned()))?;
            assert_eq!(
                NotebookPermissionsRow::count_active_write_grants(notebook_id, &decision_log, now)?
                    .0,
                0
            );
            Ok(())
        })
    }

    #[test]
    fn grant_source_surfaces_pipeline_match_and_resource_grants() {
        use super::grant_source;
        use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
        use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
        use cloud_terrastodon_execution::OperationAuthorizationScope;
        use cloud_terrastodon_execution::PipelineInputMatch;
        use cloud_terrastodon_execution::ResourceCapabilityGrant;
        use cloud_terrastodon_execution::ResourceCapabilityRight;
        use cloud_terrastodon_execution::ResourceKind;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;

        let base_permit =
            |pipeline_match, resource_grants, scope| OperationAuthorizationPermitDetails {
                pipeline_match,
                resource_grants,
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: "example::Speak".to_owned(),
                granted_at: Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: None,
                scope,
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: TransitiveActionSubspaceSnapshot {
                    operation: "example::Speak".to_owned(),
                    subspace: "default".to_owned(),
                    direct_effects: Vec::new(),
                    children: Vec::new(),
                },
                rule_id: None,
                note: None,
            };

        let digest_permit = base_permit(
            Some(PipelineInputMatch::ExactValueDigest {
                shape: "String".to_owned(),
                value_digest: "sha256:abc".to_owned(),
            }),
            Vec::new(),
            OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
        );
        assert_eq!(
            grant_source(&digest_permit),
            "Grant · Global · Any arguments · Pinned input (String)"
        );

        let stream_permit = base_permit(
            Some(PipelineInputMatch::ResourceIdentity {
                kind: ResourceKind::LiveStreamHandle,
                id: "stream-1".to_owned(),
            }),
            vec![ResourceCapabilityGrant {
                kind: ResourceKind::LiveStreamHandle,
                id: Some("stream-1".to_owned()),
                allowed_rights: vec![ResourceCapabilityRight::Read],
                live_handle_id: None,
                generation: Some(0),
                delegatable: false,
            }],
            OperationAuthorizationScope::Cell {
                notebook_id: "nb-1".to_owned(),
                cell_id: "cell-2".to_owned(),
                expression_digest: None,
                origin: ExecutionOrigin::User,
            },
        );
        assert_eq!(
            grant_source(&stream_permit),
            "Grant · This cell · Any arguments · Pinned stream · 1 resource · cell-2"
        );
    }
}
