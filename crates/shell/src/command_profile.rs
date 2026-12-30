use crate::CommandProfileId;
use crate::RuleContribution;
use crate::RuleHistory;
use crate::RuleVerdict;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use eyre::Result;
use facet::Facet;
use jiff::Timestamp;
use teamy_cancellation::CancellationScope;

/// The enabled rules of one named profile. Each rule inspects the tagged
/// [`AuthorizationDecisionRequest`] enum (`Execution` vs `ResultDisclosure`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct CommandProfile {
    pub id: CommandProfileId,
    pub rules: Vec<ShellRuleEntry>,
}

impl CommandProfile {
    /// Evaluate the profile's unified rules in isolation, without consuming or
    /// inheriting a saved grant. Tests distinguish an abstention from an
    /// explicit request to ask.
    pub async fn verdict(
        &self,
        request: &AuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        ShellRuleEngine::new(self.rules.clone())
            .evaluate_rules(request, now, cancellation)
            .await
    }
    // Frozen differential oracle from before the mandatory rule migration.
    #[cfg(test)]
    fn permits_chat_access(request: &OperationAuthorizationDecisionRequest) -> bool {
        use crate::agent_chat::*;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_registry::canonical_operation_name;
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
    /// Record a manual notebook play that stops for a decision before the
    /// command can be prepared. Permitted stages and fresh confirmations
    /// are checked again with concrete arguments and an attempt ID.
    pub fn review_notebook(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        decision_log: &OperationAuthorizationDecisionLog,
        history: &RuleHistory,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        let (decision, _) =
            self.review_notebook_explained(request, decision_log, history, now, cancellation)?;
        Ok(decision)
    }

    /// Same as [`Self::review_notebook`], also returning the contributing rules
    /// in evaluation order for per-cell permission inspection.
    pub fn review_notebook_explained(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        decision_log: &OperationAuthorizationDecisionLog,
        history: &RuleHistory,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<(OperationAuthorizationDecision, Vec<RuleContribution>)> {
        let (result, trace) = futures::executor::block_on(ShellRuleEngine::explain_audited(
            self.evaluate_at(request, &[], Some(decision_log), false, now, cancellation),
        ));
        let decision = result?;
        let contributions = trace.contributions.clone();
        if matches!(&decision, OperationAuthorizationDecision::Deny(_))
            || matches!(&decision, OperationAuthorizationDecision::Ask(ask) if !ask.requires_confirmation)
        {
            history.record_audited(
                &AuthorizationDecisionRequest::execution(request.clone()),
                &self.id,
                RuleVerdict::from(&decision),
                trace,
                crate::RuleCheckMode::AdmissionInspect,
            );
        }
        Ok((decision, contributions))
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
        let (decision, _) =
            self.evaluate_sync_explained(request, base_rules, decision_log, now, cancellation)?;
        Ok(decision)
    }

    /// Same as [`Self::evaluate_sync`], also returning the contributing rules
    /// in evaluation order.
    pub fn evaluate_sync_explained(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        base_rules: &[ShellRuleEntry],
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<(OperationAuthorizationDecision, Vec<RuleContribution>)> {
        let (result, contributions) = futures::executor::block_on(ShellRuleEngine::explain(
            self.evaluate_at(request, base_rules, decision_log, false, now, cancellation),
        ));
        Ok((result?, contributions))
    }

    /// Evaluate `request` through `base_rules`, this profile's composed `ct` shell
    /// rules and an optional decision log.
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
        let mut rules = base_rules.to_vec();
        rules.extend(self.rules.iter().cloned());
        if !request.effective_caller().is_human()
            && !rules
                .iter()
                .any(|rule| rule.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID)
        {
            rules.push(ShellRuleEngine::chat_baseline()?);
        }
        let mut engine = ShellRuleEngine::new(rules).ask_by_default(true);
        if let Some(log) = decision_log {
            engine = engine.with_decision_log(log.clone());
        }
        engine
            .decide_at(request, now, cancellation, consume_log_use)
            .await
    }
}

cloud_terrastodon_registry::register_thing!(CommandProfile);

#[cfg(test)]
mod tests {
    use super::CommandProfile;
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
    use eyre::Result;
    use jiff::Timestamp;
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
                CommandProfile {
                    rules: vec![crate::ShellRuleEntry {
                        revision: None,
                        id: "reads".parse()?,
                        expression: "if { $request.read_only | is true } { permit }".parse()?,
                    }],
                    ..Default::default()
                },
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
    async fn absent_rules_ask_for_both_principals_and_grants_remain_separate() -> Result<()> {
        let strict = CommandProfile::default();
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
                // Both operations start without authority.
                assert!(matches!(
                    strict
                        .evaluate_at(&human_read, &[], Some(&log), false, now, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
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
                        delegatable: false,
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
                eyre::Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod chat_scope_parity {
    use super::*;
    use crate::AgentChatThreadId;
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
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
                            revision: None,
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
                                .evaluate_rules(
                                    &AuthorizationDecisionRequest::execution(req),
                                    Timestamp::now(),
                                    &scope,
                                )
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
                                .evaluate_rules(
                                    &AuthorizationDecisionRequest::execution(request.clone()),
                                    Timestamp::now(),
                                    &scope,
                                )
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
