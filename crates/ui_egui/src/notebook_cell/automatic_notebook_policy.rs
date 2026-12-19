use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::ReadOnlyAuthorizationPolicy;
use cloud_terrastodon_shell::AgentCommandPolicy;
use jiff::Timestamp;

/// Automatic evaluation can inspect agent permissions but cannot dispatch as an
/// agent, including when the caller switch only becomes known after row binding.
pub(super) struct AutomaticNotebookPolicy {
    pub agent: Option<AgentCommandPolicy>,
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
        if request.origin == ExecutionOrigin::Agent {
            return Box::pin(async move {
                Ok(request.deny(
                    Timestamp::now(),
                    "Run as agent requires an explicit notebook play".into(),
                ))
            });
        }
        ReadOnlyAuthorizationPolicy.preview(request)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.inspect(request)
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
    async fn run_as_automatic_preview_uses_selected_profile_without_admitting_execution()
    -> Result<()> {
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
                    // Even a late-bound expression that bypasses the editor's static
                    // classification still meets the automatic policy at admission.
                    let blocked = "run-as agent { echo hi }"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare(&executor)
                        .await
                        .err()
                        .expect("agent dispatch must be blocked");
                    assert!(
                        format!("{blocked:#}").contains("explicit notebook play"),
                        "{blocked:#}"
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}
