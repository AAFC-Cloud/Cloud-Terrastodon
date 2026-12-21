use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::ReadOnlyAuthorizationPolicy;
use cloud_terrastodon_shell::AgentCommandPolicy;
use jiff::Timestamp;

/// Automatic evaluation requires a read-only plan and the selected agent
/// profile's permission. It never opens an interactive approval prompt.
pub(super) struct AutomaticNotebookPolicy {
    pub agent: Option<AgentCommandPolicy>,
}

impl AutomaticNotebookPolicy {
    fn admit<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        consume: bool,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            let read = ReadOnlyAuthorizationPolicy.preview(request).await?;
            if request.origin != ExecutionOrigin::Agent
                || !matches!(read, OperationAuthorizationDecision::Abstain)
            {
                return Ok(read);
            }
            let Some(agent) = &self.agent else {
                return Ok(request.deny(Timestamp::now(), "Missing notebook agent profile".into()));
            };
            if consume {
                agent.evaluate(request).await
            } else {
                agent.inspect(request).await
            }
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
        if request.origin == ExecutionOrigin::Agent
            && let Some(agent) = &self.agent
        {
            return agent.preview(request);
        }
        self.inspect(request)
    }

    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, false)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, true)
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
    use cloud_terrastodon_shell::AuthPreflightReport;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::CommandProfile;
    use cloud_terrastodon_shell::ShellVariables;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn notebook_agent_reads_saved_gates_after_profile_warmup() -> Result<()> {
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_shell::AgentApprovalRule;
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
                let _rules = store.load()?;
                let _profile = CommandProfile::read_only_core()?;
                let run = async || {
                    let executor =
                        parent.with_authorization_policy(Arc::new(AutomaticNotebookPolicy {
                            agent: Some(AgentCommandPolicy::new(
                                CommandProfile::read_only_core()?,
                                store.clone(),
                                log.for_job(parent.cancellation()),
                            )),
                        }));
                    "run-as agent { echo hi }"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&vars), true)
                        .await?
                        .invoke_with_variables(&executor, &vars)
                        .await
                };
                let echo = "echo".parse()?;
                assert_eq!(run().await?.peek_facet().unwrap().as_str(), Some("hi"));
                store.set(&echo, AgentApprovalRule::Deny)?;
                assert!(
                    run().await.is_err(),
                    "a new denial must take effect after a successful run"
                );
                store.set(&echo, AgentApprovalRule::Allow)?;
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
                for (profile, expected) in [
                    (CommandProfile::always_ask(), "Ask"),
                    (CommandProfile::read_only_core()?, "Permit"),
                ] {
                    let executor =
                        parent.with_authorization_policy(Arc::new(AutomaticNotebookPolicy {
                            agent: Some(AgentCommandPolicy::new(
                                profile,
                                store.clone(),
                                OperationAuthorizationDecisionLog::in_memory(),
                            )),
                        }));
                    let vars = ShellVariables::default();
                    let preview = "if { echo yes } { auth preflight 'run-as agent { echo hi }' }"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&vars), true)
                        .await?
                        .invoke_with_variables(&executor, &vars)
                        .await?;
                    let report = preview.peek_facet().unwrap().get::<AuthPreflightReport>()?;
                    assert_eq!(report.stages[1].decision, expected);
                    let mut expression =
                        "run-as agent { echo hi }".parse::<CloudTerrastodonShellExpression>()?;
                    assert!(expression.is_read_only_with_variables(&vars)?);
                    let plan = expression
                        .prepare_notebook_with_variables(&executor, Some(&vars), true)
                        .await;
                    if expected == "Permit" {
                        let output = plan?.invoke_with_variables(&executor, &vars).await?;
                        assert_eq!(output.peek_facet().unwrap().as_str(), Some("hi"));
                        let mut azure = "run-as agent { az rg list }"
                            .parse::<CloudTerrastodonShellExpression>()?;
                        assert!(azure.is_read_only_with_variables(&vars)?);
                        let denial = azure
                            .prepare_notebook_with_variables(&executor, Some(&vars), true)
                            .await
                            .err()
                            .expect("the agent rule still requires explicit identity");
                        assert!(format!("{denial:#}").contains("built-in:azure-explicit-identity"));
                    } else {
                        assert!(plan.is_err(), "automatic execution cannot approve an Ask");
                    }
                }
                eyre::Ok(())
            })
            .await
    }
}
