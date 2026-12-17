use crate::AgentApprovalRule;
use crate::AgentChatSettings;
use crate::AgentRuleId;
use crate::CommandProfileId;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::agent_chat::AgentChatRenameArgs;
use crate::as_command::AsCommand;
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
use std::sync::OnceLock;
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
    /// `agent chat rename`).
    pub fn read_only_core() -> Result<Self> {
        static CACHE: OnceLock<CommandProfile> = OnceLock::new();
        if let Some(cached) = CACHE.get() {
            return Ok(cached.clone());
        }
        let core_shapes: [(&str, &'static Shape); 7] = [
            (
                "built-in:profile-core-variable-set",
                VariableSetCommand::SHAPE,
            ),
            ("built-in:profile-core-trace", TraceCommand::SHAPE),
            ("built-in:profile-core-debug", DebugCommand::SHAPE),
            ("built-in:profile-core-info", InfoCommand::SHAPE),
            ("built-in:profile-core-warn", WarnCommand::SHAPE),
            ("built-in:profile-core-error", ErrorCommand::SHAPE),
            (
                "built-in:profile-core-agent-thread-rename",
                AgentChatRenameArgs::SHAPE,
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
        rules.push(Self::as_without_max_tokens_rule(
            "built-in:profile-core-as-without-max-tokens",
        )?);
        Ok(CACHE
            .get_or_init(|| Self {
                id: CommandProfileId::built_in_read_only_core(),
                name: "Read-only + Workspace Core".to_owned(),
                description: "Allow read-only operations plus local variables, logs, and thread naming. Ask before other writes.".to_owned(),
                principal: ExecutionOrigin::Agent,
                read_only_subspaces_permitted: true,
                force_ask: false,
                deny_writes: false,
                rules,
            })
            .clone())
    }

    /// Default Human Notebook profile (`built-in:strict-ask`): permits read-only
    /// subspaces plus local workspace variables and log output on manual Run while
    /// asking before other writes unless granted in the Notebook hierarchy.
    pub fn strict_ask() -> Result<Self> {
        static CACHE: OnceLock<CommandProfile> = OnceLock::new();
        if let Some(cached) = CACHE.get() {
            return Ok(cached.clone());
        }
        let workspace_core_shapes: [(&str, &'static Shape); 6] = [
            (
                "built-in:strict-ask-variable-set",
                VariableSetCommand::SHAPE,
            ),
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
        Ok(CACHE
            .get_or_init(|| Self {
                id: CommandProfileId::built_in_strict_ask(),
                name: "Strict ask on writes".to_owned(),
                description: "Run read-only cells, local variables, and log statements directly; ask before other writes unless granted in the Notebook permission hierarchy.".to_owned(),
                principal: ExecutionOrigin::User,
                read_only_subspaces_permitted: true,
                force_ask: false,
                deny_writes: false,
                rules,
            })
            .clone())
    }

    /// Monotonic profile that asks before every operation while keeping denials blocked.
    pub fn always_ask() -> Self {
        Self {
            id: CommandProfileId::built_in_always_ask(),
            name: "Always ask".to_owned(),
            description:
                "Ask before actions even when saved rules allow them. Denied actions stay blocked."
                    .to_owned(),
            principal: ExecutionOrigin::Agent,
            read_only_subspaces_permitted: false,
            force_ask: true,
            deny_writes: false,
            rules: Vec::new(),
        }
    }

    /// Monotonic read-only profile that allows read-only operations and denies writes.
    pub fn read_only() -> Result<Self> {
        static CACHE: OnceLock<CommandProfile> = OnceLock::new();
        if let Some(cached) = CACHE.get() {
            return Ok(cached.clone());
        }
        let rules = vec![Self::as_without_max_tokens_rule(
            "built-in:profile-core-as-without-max-tokens",
        )?];
        Ok(CACHE
            .get_or_init(|| Self {
                id: CommandProfileId::built_in_read_only(),
                name: "Read-only".to_owned(),
                description:
                    "Allow read-only commands and transformations. Deny all write operations."
                        .to_owned(),
                principal: ExecutionOrigin::Agent,
                read_only_subspaces_permitted: true,
                force_ask: false,
                deny_writes: true,
                rules,
            })
            .clone())
    }

    fn as_without_max_tokens_rule(rule_id: &str) -> Result<ShellRuleEntry> {
        Ok(ShellRuleEntry {
            id: rule_id.parse::<AgentRuleId>()?,
            expression: ShellRuleExpression::BUILT_IN_AS_WITHOUT_MAX_TOKENS_EXPRESSION.parse()?,
        })
    }

    pub fn manual() -> Self {
        Self {
            id: CommandProfileId::manual(),
            name: "Command defaults".to_owned(),
            description: "Use command defaults and saved rules. Optionally permit reads for a limited time in this chat.".to_owned(),
            force_ask: false,
            ..Self::always_ask()
        }
    }

    /// Shipped selectable profiles for Agent execution.
    pub fn built_in_agent_profiles() -> Result<Vec<Self>> {
        Ok(vec![
            Self::read_only_core()?,
            Self::manual(),
            Self::always_ask(),
            Self::read_only()?,
        ])
    }

    /// Shipped selectable profiles for Human Notebook execution.
    pub fn built_in_human_profiles() -> Result<Vec<Self>> {
        Ok(vec![
            Self::strict_ask()?,
            Self::always_ask(),
            Self::read_only()?,
        ])
    }

    /// Resolve a built-in profile by its identifier.
    pub fn resolve_built_in(id: &CommandProfileId) -> Result<Option<Self>> {
        match id.as_str() {
            CommandProfileId::BUILT_IN_MANUAL => Ok(Some(Self::manual())),
            CommandProfileId::BUILT_IN_READ_ONLY_CORE => Ok(Some(Self::read_only_core()?)),
            CommandProfileId::BUILT_IN_STRICT_ASK => Ok(Some(Self::strict_ask()?)),
            CommandProfileId::BUILT_IN_ALWAYS_ASK => Ok(Some(Self::always_ask())),
            CommandProfileId::BUILT_IN_READ_ONLY => Ok(Some(Self::read_only()?)),
            _ => Ok(None),
        }
    }

    // Frozen differential oracle from before the mandatory rule migration.
    #[cfg(test)]
    fn permits_chat_access(request: &OperationAuthorizationDecisionRequest) -> bool {
        use crate::agent_chat::*;
        if request.origin != ExecutionOrigin::Agent {
            return true;
        }
        if [AgentChatListArgs::SHAPE, AgentChatDraftListArgs::SHAPE]
            .into_iter()
            .any(|shape| request.operation == canonical_operation_name(shape))
        {
            return false;
        }
        static SCOPED: std::sync::LazyLock<std::collections::HashSet<String>> =
            std::sync::LazyLock::new(|| {
                [
                    AgentChatRenameArgs::SHAPE,
                    AgentChatStatusArgs::SHAPE,
                    AgentChatShowArgs::SHAPE,
                    AgentChatExportArgs::SHAPE,
                    AgentChatTranscriptArgs::SHAPE,
                    AgentChatDriverShowArgs::SHAPE,
                    AgentChatEventListArgs::SHAPE,
                    AgentChatEventWatchArgs::SHAPE,
                    AgentChatLimitsShowArgs::SHAPE,
                    AgentChatLimitsWatchArgs::SHAPE,
                    AgentChatMessageListArgs::SHAPE,
                    AgentChatContextListArgs::SHAPE,
                    AgentChatContextShowArgs::SHAPE,
                    AgentChatContextDiffArgs::SHAPE,
                    AgentChatContextExportArgs::SHAPE,
                    AgentChatForkShowArgs::SHAPE,
                    AgentChatToolListArgs::SHAPE,
                    AgentChatToolCallListArgs::SHAPE,
                    AgentChatToolCallShowArgs::SHAPE,
                ]
                .into_iter()
                .map(canonical_operation_name)
                .collect()
            });
        if !SCOPED.contains(&request.operation) {
            return true;
        }
        let Some(caller) = request.scope_context.thread_id.as_deref() else {
            return false;
        };
        request.canonical_arguments.as_ref().and_then(|a| {
            a.as_value()
                .as_object()?
                .get("chat_id")?
                .as_string()
                .map(|s| s.as_str())
        }) == Some(caller)
    }
    fn as_max_tokens(request: &OperationAuthorizationDecisionRequest) -> Option<u64> {
        let value = request.canonical_arguments.as_ref()?.as_value();
        let max_tokens = value.as_object()?.get("max_tokens")?;
        if max_tokens.is_null() {
            return None;
        }
        max_tokens.as_number()?.to_u64()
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
        if let Some(deny) = request.revoked_denial(now) {
            return Ok(deny);
        }
        let mut combined_rules = Vec::with_capacity(base_rules.len() + self.rules.len());
        combined_rules.extend(base_rules.iter().cloned());
        if !request.effective_caller().is_human()
            && !combined_rules
                .iter()
                .any(|rule| rule.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID)
        {
            combined_rules.push(ShellRuleEngine::chat_baseline()?);
        }
        combined_rules.extend(self.rules.iter().cloned());
        let engine = ShellRuleEngine::new(combined_rules);

        let rule_decision = engine.evaluate_rules(request, now, cancellation).await?;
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
                    reason: format!("Profile `{}` denies non-read-only operations", self.id),
                    scope: OperationAuthorizationScope::GlobalForOrigin(request.origin),
                    rule_id: Some(self.id.as_str().to_owned()),
                },
            ));
        }

        // A manual Always Ask confirmation is valid only for this play. Never
        // let existing persistent grants or profile allow rules satisfy it.
        if self.force_ask
            && request.origin == ExecutionOrigin::User
            && request.scope_context.cell_run_id.is_some()
            && let Some(log) = decision_log
        {
            return log.cell_confirmation_at(request, now, consume_log_use);
        }

        // Check decision log denials first so explicit denials always override profile permits.
        let log_decision = match decision_log {
            Some(log) => Some(
                if consume_log_use
                    && !self.force_ask
                    && (request.unowned_resources().next().is_some()
                        || !matches!(&rule_decision, OperationAuthorizationDecision::Permit(_)))
                {
                    log.evaluate_at(request, now)?
                } else {
                    log.inspect_at(request, now)?
                },
            ),
            None => None,
        };
        if let Some(OperationAuthorizationDecision::Deny(deny)) = &log_decision {
            return Ok(OperationAuthorizationDecision::Deny(deny.clone()));
        }

        if let Some(ask) = request.resource_ask(&[]) {
            if !matches!(
                log_decision,
                Some(OperationAuthorizationDecision::Permit(_))
            ) {
                return Ok(ask);
            }
            if !self.force_ask
                && let Some(permit) = log_decision
            {
                return Ok(permit);
            }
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

        if request.origin == ExecutionOrigin::Agent
            && request.operation == canonical_operation_name(AsCommand::SHAPE)
            && Self::as_max_tokens(request).is_some()
        {
            return Ok(OperationAuthorizationDecision::Ask(
                OperationAuthorizationAskDetails {
                    reason: Some(
                        "Output formatting with --max-tokens requires approval unless permitted"
                            .to_owned(),
                    ),
                    ..ask_details
                },
            ));
        }

        if self.read_only_subspaces_permitted
            && !request.operation.starts_with("ctmp/")
            && !self.force_ask
            && is_read_only
            && let Some(snapshot) = request.subspace_snapshot.clone()
        {
            return Ok(OperationAuthorizationDecision::permit(
                OperationAuthorizationPermitDetails {
                    pipeline_match: None,
                    resource_grants: Vec::new(),
                    granted_by: None,
                    review_tx_id: None,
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
    use crate::AsFormat;
    use crate::CommandProfileId;
    use crate::as_command::AsCommand;
    use crate::info_command::InfoCommand;
    use crate::variable_set_command::VariableSetCommand;
    use cloud_terrastodon_execution::CanonicalOperationArguments;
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
    use std::num::NonZeroU64;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn agent_needs_active_baseline_and_foreign_resource_grant() -> Result<()> {
        use crate::CommandProfilePolicy;
        use crate::ShellRuleEngine;
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
        use cloud_terrastodon_execution::OperationAuthorizationPolicy;
        use cloud_terrastodon_execution::ResourceCapabilityRight;
        use cloud_terrastodon_execution::ResourceDescriptor;
        use cloud_terrastodon_execution::ResourceKind;
        let mut req = request("example", vec![Effect::Read], ExecutionOrigin::Agent, "n");
        let policy = |rules| {
            eyre::Ok(CommandProfilePolicy::new(
                CommandProfile::read_only_core()?,
                rules,
                OperationAuthorizationDecisionLog::in_memory(),
            ))
        };
        assert!(matches!(
            policy(vec![])?.evaluate(&req).await?,
            OperationAuthorizationDecision::Deny(_)
        ));
        let policy = policy(ShellRuleEngine::with_shipped_built_ins()?.rules().to_vec())?;
        assert!(matches!(
            policy.evaluate(&req).await?,
            OperationAuthorizationDecision::Permit(_)
        ));
        req.resources.push(ResourceDescriptor {
            kind: ResourceKind::LiveFileHandle,
            id: "private".into(),
            owner: CallerPrincipal::Human,
            live_handle_id: None,
            generation: 0,
            rights: vec![],
            required_rights: vec![ResourceCapabilityRight::Read],
            revoked: false,
            label: None,
        });
        assert!(matches!(
            policy.evaluate(&req).await?,
            OperationAuthorizationDecision::Ask(_)
        ));
        req.resources[0].revoked = true;
        assert!(matches!(
            policy.evaluate(&req).await?,
            OperationAuthorizationDecision::Deny(_)
        ));
        Ok(())
    }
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
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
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

    fn as_request(
        max_tokens: Option<u64>,
        origin: ExecutionOrigin,
    ) -> Result<OperationAuthorizationDecisionRequest> {
        let operation = canonical_operation_name(AsCommand::SHAPE);
        let command = AsCommand {
            format: Some(AsFormat::Text),
            max_tokens: max_tokens.and_then(NonZeroU64::new),
        };
        let canonical =
            CanonicalOperationArguments::from_json_str(&facet_json::to_string(&command)?)?;
        Ok(OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: operation.clone(),
            argument_shapes: Vec::new(),
            canonical_arguments: Some(canonical),
            presented_arguments: None,
            subspace_snapshot: Some(snapshot(&operation, Vec::new())),
            origin,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        })
    }

    #[tokio::test]
    async fn as_without_max_tokens_is_permitted_and_a_ceiling_asks_until_permitted() -> Result<()> {
        let core = CommandProfile::read_only_core()?;
        let read_only = CommandProfile::read_only()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::UNIX_EPOCH;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let without = as_request(None, ExecutionOrigin::Agent)?;
                for profile in [&core, &read_only] {
                    assert!(matches!(
                        profile
                            .evaluate_at(&without, &[], None, false, now, &scope)
                            .await?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                }

                let with = as_request(Some(100_000), ExecutionOrigin::Agent)?;
                for profile in [&core, &read_only] {
                    assert!(matches!(
                        profile
                            .evaluate_at(&with, &[], None, false, now, &scope)
                            .await?,
                        OperationAuthorizationDecision::Ask(_)
                    ));
                }

                let user = as_request(Some(100_000), ExecutionOrigin::User)?;
                assert!(matches!(
                    core.evaluate_at(&user, &[], None, false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));

                let operation = canonical_operation_name(AsCommand::SHAPE);
                log.record_decision(OperationAuthorizationDecisionResponse::permit(
                    OperationAuthorizationPermitDetails {
                        pipeline_match: None,
                        resource_grants: Vec::new(),
                        granted_by: None,
                        review_tx_id: None,
                        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                        operation: operation.clone(),
                        granted_at: now,
                        grant_timespan: None,
                        execution_timeout: None,
                        max_uses: None,
                        scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent),
                        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: snapshot(&operation, Vec::new()),
                        rule_id: None,
                        note: None,
                    },
                ))?;
                assert!(matches!(
                    core.evaluate_at(&with, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn strict_ask_separates_human_and_agent_grants_and_read_only_denies_writes() -> Result<()>
    {
        let strict = CommandProfile::strict_ask()?;
        let read_only = CommandProfile::read_only()?;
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
                        pipeline_match: None,
                        resource_grants: Vec::new(),
                        granted_by: None,
                        review_tx_id: None,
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

#[cfg(test)]
mod chat_scope_parity {
    use super::*;
    use crate::{AgentChatThreadId, CloudTerrastodonShellExpression};
    use cloud_terrastodon_execution::{CallerPrincipal, OperationAuthorizationScopeContext};
    use teamy_cancellation::CancellationToken;
    #[tokio::test]
    async fn chat_exception_requires_explicit_action() -> Result<()> {
        let target = AgentChatThreadId::new();
        let expr: CloudTerrastodonShellExpression = format!("agent chat show {target}").parse()?;
        let request = expr.single_stage()?.to_decision_request(
            ExecutionOrigin::Agent,
            OperationAuthorizationScopeContext::default().with_thread_id("other"),
        );
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for (action, allow) in [("permit", false), ("permit --chat-access", true)] {
                    let engine = ShellRuleEngine::new(vec![
                        ShellRuleEngine::chat_baseline()?,
                        ShellRuleEntry {
                            id: "reviewed".parse()?,
                            expression: action.parse()?,
                        },
                    ]);
                    assert_eq!(
                        matches!(
                            engine
                                .evaluate_at(&request, Timestamp::now(), &scope)
                                .await?,
                            OperationAuthorizationDecision::Permit(_)
                        ),
                        allow
                    );
                }
                eyre::Ok(())
            })
            .await
    }
    #[tokio::test]
    async fn legacy_chat_matrix() -> Result<()> {
        let a = AgentChatThreadId::new().to_string();
        let b = AgentChatThreadId::new().to_string();
        let engine = ShellRuleEngine::with_shipped_built_ins()?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for principal in [
                    CallerPrincipal::Human,
                    CallerPrincipal::AgentChat { chat_id: a.clone() },
                    CallerPrincipal::AgentChat { chat_id: b.clone() },
                    CallerPrincipal::AnonymousAgent,
                    CallerPrincipal::NotebookCell {
                        notebook_id: "nb".into(),
                        cell_id: "1".into(),
                        origin: ExecutionOrigin::Agent,
                        chat_id: Some(a.clone()),
                    },
                    CallerPrincipal::NotebookCell {
                        notebook_id: "nb".into(),
                        cell_id: "1".into(),
                        origin: ExecutionOrigin::User,
                        chat_id: None,
                    },
                ] {
                    for target in [&a, &b] {
                        assert!(
                            format!("agent chat delete {target}")
                                .parse::<CloudTerrastodonShellExpression>()
                                .is_err()
                        );
                        let call = crate::agent_chat::ChatCallId::default();
                        let review: CloudTerrastodonShellExpression = format!(
                            "review respond {target} {call} --revision 1 --decision permit"
                        )
                        .parse()?;
                        let target_caller = CallerPrincipal::AgentChat {
                            chat_id: target.clone(),
                        };
                        let req = review.single_stage()?.to_decision_request(
                            principal.origin(),
                            OperationAuthorizationScopeContext {
                                thread_id: principal.chat_id().map(str::to_owned),
                                ..Default::default()
                            },
                        );
                        assert!(!matches!(
                            engine
                                .evaluate_rules(&req, Timestamp::now(), &scope)
                                .await?,
                            OperationAuthorizationDecision::Permit(_)
                        ));
                        assert_eq!(
                            cloud_terrastodon_execution::validate_review_authority(
                                &principal,
                                &target_caller,
                                &[],
                                &[]
                            )
                            .is_ok(),
                            principal.is_human()
                                || principal.chat_id().is_some_and(|id| id != target)
                        );
                        for command in [
                            format!("agent chat show {target}"),
                            format!("agent chat context list {target}"),
                            format!("agent chat draft list {target}"),
                            format!("agent chat draft create {target} text"),
                            format!("agent chat rename {target} title"),
                            "agent chat list".into(),
                        ] {
                            let expr: CloudTerrastodonShellExpression = command.parse()?;
                            let context = OperationAuthorizationScopeContext {
                                thread_id: principal.chat_id().map(str::to_owned),
                                ..Default::default()
                            };
                            let mut request = expr
                                .single_stage()?
                                .to_decision_request(principal.origin(), context);
                            request.caller = Some(principal.clone());
                            let old = CommandProfile::permits_chat_access(&request)
                                && (principal.is_human()
                                    || !command.starts_with("agent chat draft "));
                            let new = engine
                                .evaluate_rules(&request, Timestamp::now(), &scope)
                                .await?;
                            assert_eq!(
                                old,
                                !matches!(new, OperationAuthorizationDecision::Deny(_)),
                                "{principal:?} {command}"
                            );
                        }
                    }
                }
                eyre::Ok(())
            })
            .await
    }
}
