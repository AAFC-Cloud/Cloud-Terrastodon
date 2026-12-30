use super::notebook_cell_event::NotebookCellEvent;
use super::notebook_cell_permission_stage::NotebookCellPermissionStage;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::ReadOnlyAuthorizationPolicy;
use cloud_terrastodon_shell::AgentCommandPolicy;
use cloud_terrastodon_shell::CommandProfilePolicy;
use cloud_terrastodon_shell::RuleContribution;
use cloud_terrastodon_shell::ShellRuleEngine;
use jiff::Timestamp;
use tokio::sync::mpsc;

/// Automatic evaluation requires a read-only plan and the selected agent
/// profile's permission. It never opens an interactive approval prompt.
pub(super) struct AutomaticNotebookPolicy {
    pub agent: Option<AgentCommandPolicy>,
    pub human: CommandProfilePolicy,
    pub events: Option<mpsc::UnboundedSender<NotebookCellEvent>>,
}

impl AutomaticNotebookPolicy {
    fn record(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        decision: &OperationAuthorizationDecision,
        contributions: &[RuleContribution],
    ) {
        if let Some(events) = &self.events {
            let entry = NotebookCellPermissionStage::from_decision(
                NotebookCellPermissionStage::command_label(&request.operation),
                request,
                decision,
                contributions,
                true,
                true,
            );
            let _ = events.send(NotebookCellEvent::Permission(entry));
        }
    }

    fn admit<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        record_event: bool,
        check: impl FnOnce(
            &'a dyn OperationAuthorizationPolicy,
            &'a OperationAuthorizationDecisionRequest,
        ) -> ExecutionFuture<'a, OperationAuthorizationDecision>
        + Send
        + 'a,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            let read = ReadOnlyAuthorizationPolicy.preview(request).await?;
            if !matches!(read, OperationAuthorizationDecision::Abstain) {
                if record_event {
                    self.record(request, &read, &[]);
                }
                return Ok(read);
            }
            let policy: &dyn OperationAuthorizationPolicy =
                if request.origin == ExecutionOrigin::Agent {
                    let Some(agent) = &self.agent else {
                        let decision = request
                            .deny(Timestamp::now(), "Missing notebook safety profile".into());
                        if record_event {
                            self.record(request, &decision, &[]);
                        }
                        return Ok(decision);
                    };
                    agent
                } else {
                    &self.human
                };
            let (result, contributions) = ShellRuleEngine::explain(check(policy, request)).await;
            let decision = result?;
            if record_event {
                self.record(request, &decision, &contributions);
            }
            Ok(decision)
        })
    }
}

impl OperationAuthorizationPolicy for AutomaticNotebookPolicy {
    fn enforces_agent_profile(&self) -> bool {
        self.agent
            .as_ref()
            .is_some_and(|p| p.enforces_agent_profile())
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, false, |policy, request| policy.preview(request))
    }

    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, false, |policy, request| policy.inspect(request))
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, true, |policy, request| policy.evaluate(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::SafetyPreflightReport;
    use cloud_terrastodon_shell::ShellVariables;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn notebook_agent_reloads_rules_after_profile_warmup() -> Result<()> {
        use cloud_terrastodon_execution::CallerPrincipal;

        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let parent = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_caller(CallerPrincipal::NotebookCell {
                    notebook_id: "book".to_owned(),
                    cell_id: "cell".to_owned(),
                    origin: ExecutionOrigin::User,
                    chat_id: None,
                })
                .with_scope_context(
                    OperationAuthorizationScopeContext::default()
                        .with_notebook_id("book")
                        .with_cell_id("cell")
                        .with_surface(ExpressionSurface::NotebookCell),
                );
                let vars = ShellVariables::default();
                let log =
                    OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
                // The editor loads the rules and selected profile while opening.
                // Each invocation still gets a fresh policy and its own job log.
                let rules = store.enable_shell_rules(vec![
                    "if { $request.read_only | is true } { permit }".parse()?,
                ])?;
                let profile = rules.profile(&Default::default())?;
                let run = async || {
                    let executor =
                        parent.with_authorization_policy(Arc::new(AutomaticNotebookPolicy {
                            human: CommandProfilePolicy::new(profile.clone(), vec![], log.clone()),
                            agent: Some(AgentCommandPolicy::new(
                                Default::default(),
                                store.clone(),
                                log.for_job(parent.cancellation()),
                            )),
                            events: None,
                        }));
                    "run-as agent { echo hi }"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables_in(&executor, Some(&vars), true, &store)
                        .await?
                        .invoke_with_variables_in(&executor, &vars, &store)
                        .await
                };

                assert_eq!(run().await?.peek_facet().unwrap().as_str(), Some("hi"));
                let denial = store.propose_shell_rule(
                    None,
                    r#"if { $request.origin | is '"agent"' } { deny --reason blocked }"#.parse()?,
                    None,
                )?;
                store.review_rule(&denial.id, 1, true)?;
                assert!(
                    run().await.is_err(),
                    "a new denial must take effect after a successful run"
                );
                store.review_rule(&denial.id, 1, false)?;
                assert_eq!(run().await?.peek_facet().unwrap().as_str(), Some("hi"));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_automatic_read_uses_selected_profile_for_preview_and_dispatch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let parent = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_scope_context(
                    OperationAuthorizationScopeContext::default()
                        .with_notebook_id("book")
                        .with_cell_id("cell")
                        .with_surface(ExpressionSurface::NotebookCell),
                );
                let ask = cloud_terrastodon_shell::CommandProfileId::new("ask")?;
                store.create_profile(ask.clone(), None)?;
                let rules = store.enable_shell_rules(vec![
                    "if { $request.read_only | is true } { permit }".parse()?,
                ])?;
                for (profile, expected) in [(ask, "Ask"), (Default::default(), "Permit")] {
                    let executor =
                        parent.with_authorization_policy(Arc::new(AutomaticNotebookPolicy {
                            human: CommandProfilePolicy::new(
                                rules.profile(&Default::default())?,
                                vec![],
                                OperationAuthorizationDecisionLog::in_memory(),
                            ),
                            agent: Some(AgentCommandPolicy::new(
                                profile,
                                store.clone(),
                                OperationAuthorizationDecisionLog::in_memory(),
                            )),
                            events: None,
                        }));
                    let vars = ShellVariables::default();
                    let preview = "if { echo yes } { safety preflight 'run-as agent { echo hi }' }"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables_in(&executor, Some(&vars), true, &store)
                        .await?
                        .invoke_with_variables_in(&executor, &vars, &store)
                        .await?;
                    let report = preview
                        .peek_facet()
                        .unwrap()
                        .get::<SafetyPreflightReport>()?;
                    assert_eq!(report.stages[1].decision, expected);
                    let mut expression =
                        "run-as agent { echo hi }".parse::<CloudTerrastodonShellExpression>()?;
                    assert!(expression.is_read_only_with_variables(&vars)?);
                    let plan = expression
                        .prepare_notebook_with_variables_in(&executor, Some(&vars), true, &store)
                        .await;
                    if expected == "Permit" {
                        let output = plan?
                            .invoke_with_variables_in(&executor, &vars, &store)
                            .await?;
                        assert_eq!(output.peek_facet().unwrap().as_str(), Some("hi"));
                        let mut azure = "run-as agent { az rg list }"
                            .parse::<CloudTerrastodonShellExpression>()?;
                        assert!(azure.is_read_only_with_variables(&vars)?);
                        let denial = azure
                            .prepare_notebook_with_variables_in(
                                &executor,
                                Some(&vars),
                                true,
                                &store,
                            )
                            .await
                            .err()
                            .expect("the agent rule still requires explicit identity");
                        assert!(format!("{denial:#}").contains("built-in:azure-explicit-identity"));
                    } else {
                        let pending = plan
                            .err()
                            .expect("automatic execution cannot approve an Ask");
                        assert!(
                            pending
                                .downcast_ref::<cloud_terrastodon_execution::InvocationDenied>()
                                .is_some_and(|denial| denial.is_approval_required()),
                            "{pending:#}"
                        );
                    }
                }
                eyre::Ok(())
            })
            .await
    }
}
