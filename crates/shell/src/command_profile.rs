use crate::AgentApprovalRule;
use crate::AgentChatSettings;
use crate::AgentRuleId;
use crate::AgentThreadRenameArgs;
use crate::CommandProfileId;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::debug_command::DebugCommand;
use crate::error_command::ErrorCommand;
use crate::info_command::InfoCommand;
use crate::trace_command::TraceCommand;
use crate::variable_set_command::VariableSetCommand;
use crate::warn_command::WarnCommand;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationAskDetails;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;
use teamy_cancellation::CancellationScope;

/// Composable bundle of `ct` shell authorization rules and subspace predicates
/// replacing fixed approval-mode enums and hardcoded command allowlists.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CommandProfile {
    pub id: CommandProfileId,
    pub name: String,
    pub description: String,
    pub principal: ExecutionOrigin,
    /// Permit operations whose transitive action subspace snapshot is read-only
    /// when no explicit deny rule matches.
    pub read_only_subspaces_permitted: bool,
    /// Monotonically downgrade permits to Ask (equivalent to Always Ask).
    pub force_ask: bool,
    /// Monotonically deny operations whose transitive subspace includes non-read effects.
    pub deny_writes: bool,
    /// Ordered `ct` shell authorization rules evaluated through [`ShellRuleEngine`].
    pub rules: Vec<ShellRuleEntry>,
}

impl CommandProfile {
    /// Default Agent profile (`built-in:read-only-core`): permits `Effect::Read`
    /// subspaces plus core workspace commands (`variable set`, log messages,
    /// `agent thread rename`).
    pub fn read_only_core() -> Result<Self> {
        let core_shapes: [(&str, &'static Shape); 7] = [
            ("built-in:profile-core-variable-set", VariableSetCommand::SHAPE),
            ("built-in:profile-core-trace", TraceCommand::SHAPE),
            ("built-in:profile-core-debug", DebugCommand::SHAPE),
            ("built-in:profile-core-info", InfoCommand::SHAPE),
            ("built-in:profile-core-warn", WarnCommand::SHAPE),
            ("built-in:profile-core-error", ErrorCommand::SHAPE),
            (
                "built-in:profile-core-agent-thread-rename",
                AgentThreadRenameArgs::SHAPE,
            ),
        ];
        let mut rules = Vec::with_capacity(core_shapes.len());
        for (rule_id, shape) in core_shapes {
            let operation = canonical_operation_name(shape);
            let expression = ShellRuleExpression::for_operation_decision(
                &operation,
                None,
                AgentApprovalRule::Allow,
            )
            .wrap_err_with(|| format!("building profile rule `{rule_id}` for `{operation}`"))?;
            rules.push(ShellRuleEntry {
                id: rule_id.parse::<AgentRuleId>()?,
                expression,
            });
        }
        Ok(Self {
            id: CommandProfileId::built_in_read_only_core(),
            name: "Read-only + Workspace Core".to_owned(),
            description: "Allow read-only operations plus local variables, logs, and thread naming. Ask before other writes.".to_owned(),
            principal: ExecutionOrigin::Agent,
            read_only_subspaces_permitted: true,
            force_ask: false,
            deny_writes: false,
            rules,
        })
    }

    /// Default Human Notebook profile (`built-in:strict-ask`): permits read-only
    /// subspaces plus local workspace variables and log output on manual Run while
    /// asking before other writes unless granted in the Notebook hierarchy.
    pub fn strict_ask() -> Result<Self> {
        let workspace_core_shapes: [(&str, &'static Shape); 6] = [
            ("built-in:strict-ask-variable-set", VariableSetCommand::SHAPE),
            ("built-in:strict-ask-trace", TraceCommand::SHAPE),
            ("built-in:strict-ask-debug", DebugCommand::SHAPE),
            ("built-in:strict-ask-info", InfoCommand::SHAPE),
            ("built-in:strict-ask-warn", WarnCommand::SHAPE),
            ("built-in:strict-ask-error", ErrorCommand::SHAPE),
        ];
        let mut rules = Vec::with_capacity(workspace_core_shapes.len());
        for (rule_id, shape) in workspace_core_shapes {
            let operation = canonical_operation_name(shape);
            let expression = ShellRuleExpression::for_operation_decision(
                &operation,
                None,
                AgentApprovalRule::Allow,
            )
            .wrap_err_with(|| format!("building profile rule `{rule_id}` for `{operation}`"))?;
            rules.push(ShellRuleEntry {
                id: rule_id.parse::<AgentRuleId>()?,
                expression,
            });
        }
        Ok(Self {
            id: CommandProfileId::built_in_strict_ask(),
            name: "Strict ask on writes".to_owned(),
            description: "Run read-only cells, local variables, and log statements directly; ask before other writes unless granted in the Notebook permission hierarchy.".to_owned(),
            principal: ExecutionOrigin::User,
            read_only_subspaces_permitted: true,
            force_ask: false,
            deny_writes: false,
            rules,
        })
    }

    /// Monotonic profile that asks before every operation while keeping denials blocked.
    pub fn always_ask() -> Self {
        Self {
            id: CommandProfileId::built_in_always_ask(),
            name: "Always ask".to_owned(),
            description: "Ask before actions even when saved rules allow them. Denied actions stay blocked.".to_owned(),
            principal: ExecutionOrigin::Agent,
            read_only_subspaces_permitted: false,
            force_ask: true,
            deny_writes: false,
            rules: Vec::new(),
        }
    }

    /// Monotonic read-only profile that allows read-only operations and denies writes.
    pub fn read_only() -> Self {
        Self {
            id: CommandProfileId::built_in_read_only(),
            name: "Read-only".to_owned(),
            description: "Use saved rules for reads and transformations. Deny all write operations.".to_owned(),
            principal: ExecutionOrigin::Agent,
            read_only_subspaces_permitted: true,
            force_ask: false,
            deny_writes: true,
            rules: Vec::new(),
        }
    }

    /// Shipped selectable profiles for Agent execution.
    pub fn built_in_agent_profiles() -> Result<Vec<Self>> {
        Ok(vec![
            Self::read_only_core()?,
            Self::always_ask(),
            Self::read_only(),
        ])
    }

    /// Shipped selectable profiles for Human Notebook execution.
    pub fn built_in_human_profiles() -> Result<Vec<Self>> {
        Ok(vec![
            Self::strict_ask()?,
            Self::always_ask(),
            Self::read_only(),
        ])
    }

    /// Resolve a built-in profile by its identifier.
    pub fn resolve_built_in(id: &CommandProfileId) -> Result<Option<Self>> {
        match id.as_str() {
            CommandProfileId::BUILT_IN_READ_ONLY_CORE => Ok(Some(Self::read_only_core()?)),
            CommandProfileId::BUILT_IN_STRICT_ASK => Ok(Some(Self::strict_ask()?)),
            CommandProfileId::BUILT_IN_ALWAYS_ASK => Ok(Some(Self::always_ask())),
            CommandProfileId::BUILT_IN_READ_ONLY => Ok(Some(Self::read_only())),
            _ => Ok(None),
        }
    }

    /// Apply this profile's monotonic attenuation settings onto [`AgentChatSettings`].
    pub const fn apply_to_settings(&self, mut settings: AgentChatSettings) -> AgentChatSettings {
        if self.force_ask {
            settings.force_approval = true;
        }
        if self.deny_writes {
            settings.read_only = true;
        }
        settings
    }

    /// Synchronous helper for UI authorization preflight without requiring callers
    /// to depend on `futures` directly. Inspects decision-log entries without consuming uses.
    pub fn evaluate_sync(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        base_rules: &[ShellRuleEntry],
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        futures::executor::block_on(self.evaluate_at(
            request,
            base_rules,
            decision_log,
            false,
            now,
            cancellation,
        ))
    }

    /// Evaluate `request` through `base_rules`, this profile's composed `ct` shell
    /// rules, subspace read-only metadata, and an optional decision log.
    ///
    /// Does not consume decision-log permit uses unless `consume_log_use` is true.
    pub async fn evaluate_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        base_rules: &[ShellRuleEntry],
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        consume_log_use: bool,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        let mut combined_rules = Vec::with_capacity(base_rules.len() + self.rules.len());
        combined_rules.extend(base_rules.iter().cloned());
        combined_rules.extend(self.rules.iter().cloned());
        let engine = ShellRuleEngine::new(combined_rules);

        let rule_decision = engine.evaluate_at(request, now, cancellation).await?;
        if let OperationAuthorizationDecision::Deny(deny) = rule_decision {
            return Ok(OperationAuthorizationDecision::Deny(deny));
        }

        let is_read_only = request
            .subspace_snapshot
            .as_ref()
            .is_some_and(TransitiveActionSubspaceSnapshot::is_read_only);
        if self.deny_writes && !is_read_only {
            return Ok(OperationAuthorizationDecision::Deny(
                OperationAuthorizationDenyDetails {
                    decided_at: now,
                    operation: request.operation.clone(),
                    reason: format!(
                        "Profile `{}` denies non-read-only operations",
                        self.id
                    ),
                    scope: OperationAuthorizationScope::GlobalForOrigin(request.origin),
                    rule_id: Some(self.id.as_str().to_owned()),
                },
            ));
        }

        // Check decision log denials first so explicit denials always override profile permits.
        let log_decision = match decision_log {
            Some(log) => Some(if consume_log_use {
                log.evaluate_at(request, now)?
            } else {
                log.inspect_at(request, now)?
            }),
            None => None,
        };
        if let Some(OperationAuthorizationDecision::Deny(deny)) = &log_decision {
            return Ok(OperationAuthorizationDecision::Deny(deny.clone()));
        }

        if let OperationAuthorizationDecision::Permit(permit) = rule_decision {
            if self.force_ask {
                return Ok(OperationAuthorizationDecision::Ask(
                    OperationAuthorizationAskDetails {
                        reason: Some(format!(
                            "Profile `{}` requires explicit approval before running",
                            self.id
                        )),
                        stale_permit: None,
                        last_granted_at: None,
                    },
                ));
            }
            return Ok(OperationAuthorizationDecision::Permit(permit));
        }

        let mut ask_details = OperationAuthorizationAskDetails::default();
        if let Some(decision) = log_decision {
            match decision {
                OperationAuthorizationDecision::Permit(permit) => {
                    if self.force_ask {
                        return Ok(OperationAuthorizationDecision::Ask(
                            OperationAuthorizationAskDetails {
                                reason: Some(format!(
                                    "Profile `{}` requires explicit approval before running",
                                    self.id
                                )),
                                stale_permit: None,
                                last_granted_at: Some(permit.granted_at),
                            },
                        ));
                    }
                    return Ok(OperationAuthorizationDecision::Permit(permit));
                }
                OperationAuthorizationDecision::Ask(ask) => {
                    if ask.stale_permit.is_some() {
                        return Ok(OperationAuthorizationDecision::Ask(ask));
                    }
                    ask_details = ask;
                }
                OperationAuthorizationDecision::Abstain => {
                    if request.parent_permit.is_some() {
                        return Ok(OperationAuthorizationDecision::Abstain);
                    }
                }
                OperationAuthorizationDecision::Deny(deny) => {
                    return Ok(OperationAuthorizationDecision::Deny(deny));
                }
            }
        }

        if self.read_only_subspaces_permitted
            && !self.force_ask
            && is_read_only
            && let Some(snapshot) = request.subspace_snapshot.clone()
        {
            return Ok(OperationAuthorizationDecision::permit(
                OperationAuthorizationPermitDetails {
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: request.operation.clone(),
                    granted_at: now,
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: None,
                    scope: OperationAuthorizationScope::GlobalForOrigin(request.origin),
                    argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                    approved_subspace_snapshot: snapshot,
                    rule_id: Some(self.id.as_str().to_owned()),
                    note: Some(format!("Permitted by profile `{}` (read-only)", self.name)),
                },
            ));
        }

        if ask_details.reason.is_none() {
            ask_details.reason = Some(format!(
                "Profile `{}` requires approval for non-read-only operations",
                self.name
            ));
        }
        Ok(OperationAuthorizationDecision::Ask(ask_details))
    }
}

cloud_terrastodon_registry::register_thing!(CommandProfile);

#[cfg(test)]
mod tests {
    use super::CommandProfile;
    use crate::CommandProfileId;
    use crate::info_command::InfoCommand;
    use crate::variable_set_command::VariableSetCommand;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
    use cloud_terrastodon_execution::OperationAuthorizationDecision;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use cloud_terrastodon_registry::canonical_operation_name;
    use eyre::Result;
    use facet::Facet;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;

    fn snapshot(operation: &str, effects: Vec<Effect>) -> TransitiveActionSubspaceSnapshot {
        TransitiveActionSubspaceSnapshot {
            operation: operation.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: effects,
            children: Vec::new(),
        }
    }

    fn request(
        operation: &str,
        effects: Vec<Effect>,
        origin: ExecutionOrigin,
        notebook_id: &str,
    ) -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            operation: operation.to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: Some(snapshot(operation, effects)),
            origin,
            scope_context: OperationAuthorizationScopeContext::default()
                .with_notebook_id(notebook_id),
            parent_permit: None,
        }
    }

    #[tokio::test]
    async fn read_only_core_permits_reads_and_workspace_core_writes_while_asking_on_other_writes()
    -> Result<()> {
        let profile = CommandProfile::read_only_core()?;
        assert_eq!(profile.id, CommandProfileId::built_in_read_only_core());
        let now = Timestamp::UNIX_EPOCH;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                // Pure read subspace is permitted.
                let read_req = request(
                    "example::ResourceList",
                    vec![Effect::Read],
                    ExecutionOrigin::Agent,
                    "nb-1",
                );
                assert!(matches!(
                    profile
                        .evaluate_at(&read_req, &[], None, false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));

                // Core workspace writes (variable set, info) are permitted through ShellRuleEngine.
                for core_op in [
                    canonical_operation_name(VariableSetCommand::SHAPE),
                    canonical_operation_name(InfoCommand::SHAPE),
                ] {
                    let core_req = request(
                        &core_op,
                        vec![Effect::Write],
                        ExecutionOrigin::Agent,
                        "nb-1",
                    );
                    assert!(
                        matches!(
                            profile
                                .evaluate_at(&core_req, &[], None, false, now, &scope)
                                .await?,
                            OperationAuthorizationDecision::Permit(_)
                        ),
                        "expected {core_op} to be permitted by built-in:read-only-core"
                    );
                }

                // External write asks by default.
                let write_req = request(
                    "example::OrgAdd",
                    vec![Effect::Write],
                    ExecutionOrigin::Agent,
                    "nb-1",
                );
                assert!(matches!(
                    profile
                        .evaluate_at(&write_req, &[], None, false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
                ));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn strict_ask_separates_human_and_agent_grants_and_read_only_denies_writes() -> Result<()>
    {
        let strict = CommandProfile::strict_ask()?;
        let read_only = CommandProfile::read_only();
        let always_ask = CommandProfile::always_ask();
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::UNIX_EPOCH;

        let write_snap = snapshot("example::OrgAdd", vec![Effect::Write]);
        let human_write = request(
            "example::OrgAdd",
            vec![Effect::Write],
            ExecutionOrigin::User,
            "nb-1",
        );
        let agent_write = request(
            "example::OrgAdd",
            vec![Effect::Write],
            ExecutionOrigin::Agent,
            "nb-1",
        );
        let human_read = request(
            "example::OrgList",
            vec![Effect::Read],
            ExecutionOrigin::User,
            "nb-1",
        );

        CancellationToken::new()
            .with_async_scope(async |scope| {
                // Human read runs directly; human write asks initially.
                assert!(matches!(
                    strict
                        .evaluate_at(&human_read, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                assert!(matches!(
                    strict
                        .evaluate_at(&human_write, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
                ));

                // Grant Human on nb-1: Human is permitted, Agent still asks!
                log.record_decision(OperationAuthorizationDecisionResponse::permit(
                    OperationAuthorizationPermitDetails {
                        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                        operation: "example::OrgAdd".to_owned(),
                        granted_at: now,
                        grant_timespan: None,
                        execution_timeout: None,
                        max_uses: None,
                        scope: OperationAuthorizationScope::Notebook {
                            notebook_id: "nb-1".to_owned(),
                            origin: ExecutionOrigin::User,
                        },
                        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: write_snap,
                        rule_id: None,
                        note: None,
                    },
                ))?;
                assert!(matches!(
                    strict
                        .evaluate_at(&human_write, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                assert!(matches!(
                    strict
                        .evaluate_at(&agent_write, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
                ));

                // ReadOnly denies writes; AlwaysAsk forces Ask even on reads.
                assert!(matches!(
                    read_only
                        .evaluate_at(&human_write, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Deny(_)
                ));
                assert!(matches!(
                    always_ask
                        .evaluate_at(&human_read, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
                ));
                eyre::Ok(())
            })
            .await
    }
}
