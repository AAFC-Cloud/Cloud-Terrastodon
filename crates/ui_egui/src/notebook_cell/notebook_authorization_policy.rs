use super::NotebookCellApproval;
use super::notebook_cell_event::NotebookCellEvent;
use super::notebook_cell_permission_stage::NotebookCellPermissionStage;
use super::notebook_review_outcome::NotebookReviewOutcome;
use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_shell::AgentCommandPolicy;
use cloud_terrastodon_shell::CommandProfilePolicy;
use cloud_terrastodon_shell::RuleContribution;
use cloud_terrastodon_shell::ShellRuleEngine;
use eframe::egui::Context;
use eyre::eyre;
use teamy_cancellation::CancellationScope;
use tokio::sync::Mutex;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

pub(crate) type ApprovalPrompt = (NotebookCellApproval, oneshot::Sender<NotebookReviewOutcome>);

/// Installed on manually launched notebook cells and Omnibar refreshes. An unapproved
/// invocation suspends in its own future, preserving the row and its cursor.
pub(crate) struct NotebookAuthorizationPolicy {
    inner: CommandProfilePolicy,
    pub agent: Option<AgentCommandPolicy>,
    job: CancellationScope,
    ctx: Context,
    prompts: mpsc::UnboundedSender<ApprovalPrompt>,
    permission_events: Option<mpsc::UnboundedSender<NotebookCellEvent>>,
    review: Mutex<()>,
}

impl NotebookAuthorizationPolicy {
    pub fn new(
        inner: CommandProfilePolicy,
        ctx: Context,
        prompts: mpsc::UnboundedSender<ApprovalPrompt>,
        job: CancellationScope,
    ) -> Self {
        Self {
            inner,
            agent: None,
            job,
            ctx,
            prompts,
            permission_events: None,
            review: Mutex::new(()),
        }
    }

    pub(super) fn with_permission_events(
        mut self,
        events: mpsc::UnboundedSender<NotebookCellEvent>,
    ) -> Self {
        self.permission_events = Some(events);
        self
    }

    fn record_decision(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        decision: &OperationAuthorizationDecision,
        contributions: &[RuleContribution],
    ) {
        if let Some(events) = &self.permission_events {
            let entry = NotebookCellPermissionStage::from_decision(
                NotebookCellPermissionStage::command_label(&request.operation),
                request,
                decision,
                contributions,
                false,
                true,
            );
            let _ = events.send(NotebookCellEvent::Permission(entry));
            self.ctx.request_repaint();
        }
    }

    fn policy(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> eyre::Result<&dyn OperationAuthorizationPolicy> {
        if request.origin == ExecutionOrigin::Agent {
            self.agent
                .as_ref()
                .map(|policy| policy as &dyn OperationAuthorizationPolicy)
                .ok_or_else(|| eyre!("Missing notebook agent policy"))
        } else {
            Ok(&self.inner)
        }
    }

    fn decide<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        consume: bool,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            let inner = self.policy(request)?;
            let decide = || {
                if consume {
                    inner.evaluate(request)
                } else {
                    inner.inspect(request)
                }
            };
            let (result, contributions) = ShellRuleEngine::explain(decide()).await;
            let decision = result?;
            if !matches!(decision, OperationAuthorizationDecision::Ask(_))
                || (request.origin != ExecutionOrigin::User
                    && request.effective_caller().notebook_id().is_none())
            {
                if consume {
                    self.record_decision(request, &decision, &contributions);
                }
                return Ok(decision);
            }
            // Serialize only the approval prompts. A grant issued for an earlier
            // row may already cover the next waiter, so check again under the lock.
            let _guard = self.review.lock().await;
            let (result, contributions) = ShellRuleEngine::explain(decide()).await;
            let decision = result?;
            let OperationAuthorizationDecision::Ask(ask) = decision else {
                if consume {
                    self.record_decision(request, &decision, &contributions);
                }
                return Ok(decision);
            };
            let (sender, receiver) = oneshot::channel();
            let mut prompt = NotebookCellApproval::runtime(
                request.clone(),
                ask.reason,
                ask.requires_confirmation,
            );
            if request.origin == ExecutionOrigin::Agent
                && let Some(policy) = &self.agent
            {
                prompt.attach_profile(policy.profile().clone(), policy.store().clone());
            }
            self.prompts.send((prompt, sender)).map_err(|_| {
                eyre!(
                    "No interactive page available to review {}",
                    request.operation
                )
            })?;
            self.ctx.request_repaint();
            let approved = receiver
                .await
                .map_err(|_| eyre!("Approval cancelled for {}", request.operation))?;
            match approved {
                NotebookReviewOutcome::Granted => {
                    let (result, contributions) = ShellRuleEngine::explain(decide()).await;
                    let decision = result?;
                    self.record_decision(request, &decision, &contributions);
                    Ok(decision)
                }
                NotebookReviewOutcome::Denied {
                    details,
                    continuation,
                } => {
                    if continuation == DenyContinuationMode::Stop {
                        self.job
                            .request_cancel("Stopped by the permission reviewer");
                    }
                    let decision = OperationAuthorizationDecision::Deny(*details);
                    self.record_decision(request, &decision, &[]);
                    Ok(decision)
                }
            }
        })
    }
}

impl OperationAuthorizationPolicy for NotebookAuthorizationPolicy {
    fn enforces_agent_profile(&self) -> bool {
        self.agent
            .as_ref()
            .is_some_and(|policy| policy.enforces_agent_profile())
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.policy(request)?.preview(request).await })
    }

    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, false)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::CommandProfile;
    use cloud_terrastodon_shell::ShellVariables;
    use eyre::Result;
    use teamy_cancellation::CancellationToken;

    fn agent_request(source: &str) -> Result<OperationAuthorizationDecisionRequest> {
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_shell::ShellRunAs;
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("book")
            .with_cell_id("cell")
            .with_new_cell_run("rows".into());
        let parent = CallerPrincipal::from_scope(ExecutionOrigin::User, &context);
        let stage = source
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&ShellVariables::default())?
            .unwrap()
            .remove(0);
        let mut request = stage.to_decision_request(ExecutionOrigin::Agent, context);
        request.caller = Some(ShellRunAs::Agent.caller(&parent));
        Ok(request)
    }

    #[tokio::test]
    async fn named_azure_read_requires_account_review_before_session_use() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let log = OperationAuthorizationDecisionLog::in_memory();
        let policy = AgentCommandPolicy::new(Default::default(), store, log.clone());
        let request = agent_request("az rg list --account admin --tenant example")?;
        let omitted = agent_request("az rg list")?;
        assert!(matches!(
            policy.preview(&omitted).await?,
            OperationAuthorizationDecision::Deny(_)
        ));
        assert!(matches!(
            policy.preview(&agent_request("echo hi")?).await?,
            OperationAuthorizationDecision::Ask(_)
        ));
        let decision = policy.preview(&request).await?;
        assert!(
            matches!(decision, OperationAuthorizationDecision::Ask(_)),
            "{decision:?}"
        );
        assert!(log.history_for_operation(&request.operation)?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn unavailable_reviewer_cannot_authorize_a_policy_edit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let request = agent_request("safety rule add --command echo --action permit")?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let proposal = cloud_terrastodon_shell::ShellRuleExpression::for_agent_fields(
            &request,
            &["command".into()],
            cloud_terrastodon_shell::AgentApprovalRule::Allow,
            false,
        )?;
        let mut review = cloud_terrastodon_shell::ReviewSubmission::notebook();
        review.save_rule(proposal)?;
        review.submit(&log, Some(&store))?;
        let revision = store.load()?.rule_records().len();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (prompts, receiver) = mpsc::unbounded_channel();
                drop(receiver);
                let mut policy = NotebookAuthorizationPolicy::new(
                    CommandProfilePolicy::new(CommandProfile::default(), vec![], log.clone()),
                    Context::default(),
                    prompts,
                    scope.clone(),
                );
                policy.agent = Some(AgentCommandPolicy::new(
                    Default::default(),
                    store.clone(),
                    log.clone(),
                ));
                assert!(matches!(
                    policy.preview(&request).await?,
                    OperationAuthorizationDecision::Ask(_)
                ));
                let error = policy.evaluate(&request).await.expect_err("no reviewer");
                assert!(
                    error.to_string().contains("No interactive page"),
                    "{error:#}"
                );
                assert_eq!(store.load()?.rule_records().len(), revision);
                assert!(log.history_for_operation(&request.operation)?.is_empty());
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_one_denial_does_not_decide_later_rows() -> Result<()> {
        let first = agent_request("echo first")?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let mut prompt = NotebookCellApproval::runtime(first.clone(), None, false);
        prompt.stages[0].2.as_mut().unwrap().is_permit = false;
        prompt.submit(&log)?;
        for row in [first, agent_request("echo another")?] {
            assert!(!matches!(
                log.inspect_at(&row, jiff::Timestamp::now())?,
                OperationAuthorizationDecision::Deny(_)
            ));
        }
        Ok(())
    }

    #[tokio::test]
    async fn run_as_stop_cancels_the_job_and_continue_only_denies_the_row() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let request = agent_request("echo first")?;
        CancellationToken::new().with_async_scope(async |scope| {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let (sender, mut prompts) = mpsc::unbounded_channel();
            let mut policy = NotebookAuthorizationPolicy::new(
                CommandProfilePolicy::new(CommandProfile::default(), vec![], log.clone()),
                Context::default(),sender,scope.clone());
            policy.agent = Some(AgentCommandPolicy::new(Default::default(),AgentApprovalStore::new(dir.path().into()),log.clone()));
            for continuation in [DenyContinuationMode::Continue,DenyContinuationMode::Stop] {
                let review = async {
                    let (mut prompt, reply) = prompts.recv().await.unwrap();
                    let editor = prompt.stages[0].2.as_mut().unwrap();
                    editor.is_permit = false;
                    editor.deny.continuation = continuation;
                    editor.deny.reason = "Not this row".into();
                    reply.send(prompt.submit(&log)?).unwrap();
                    eyre::Ok(())
                };
                let (decision, result) = tokio::time::timeout(std::time::Duration::from_secs(5), async { tokio::join!(policy.evaluate(&request), review) }).await?;
                result?;
                assert!(matches!(decision?,OperationAuthorizationDecision::Deny(d) if d.reason=="Not this row"));
                assert_eq!(scope.bail_if_cancelled().is_err(), continuation == DenyContinuationMode::Stop);
            }
            eyre::Ok(())
        }).await
    }

    #[tokio::test]
    async fn run_as_existing_job_observes_saved_denials() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        store.enable_shell_rules(vec![
            "if { $request.read_only | is true } { permit }".parse()?,
        ])?;
        let blocked = agent_request("echo blocked")?;
        let other = agent_request("echo allowed")?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let (sender, mut rx) = mpsc::unbounded_channel();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let mut policy = NotebookAuthorizationPolicy::new(
                    CommandProfilePolicy::new(CommandProfile::default(), vec![], log.clone()),
                    Context::default(),
                    sender,
                    scope,
                );
                policy.agent = Some(AgentCommandPolicy::new(
                    Default::default(),
                    store.clone(),
                    log,
                ));
                assert!(matches!(
                    policy.preview(&blocked).await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                let rule = cloud_terrastodon_shell::ShellRuleExpression::for_agent_denial(
                    &blocked,
                    &["text".to_owned()],
                    false,
                )?;
                store.enable_shell_rules(vec![rule])?;
                assert!(matches!(
                    policy.preview(&blocked).await?,
                    OperationAuthorizationDecision::Deny(_)
                ));
                assert!(matches!(
                    policy.evaluate(&blocked).await?,
                    OperationAuthorizationDecision::Deny(_)
                ));
                assert!(matches!(
                    policy.evaluate(&other).await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                assert!(rx.try_recv().is_err());
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_agent_asks_as_the_cell_without_a_chat_and_resumes_once() -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_execution::ExpressionSurface;
        use std::sync::Arc;
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("book")
            .with_cell_id("cell")
            .with_surface(ExpressionSurface::NotebookCell)
            .with_new_cell_run("reviewed".into());
        let log = OperationAuthorizationDecisionLog::in_memory();
        let (sender, mut prompts) = mpsc::unbounded_channel();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let mut policy = NotebookAuthorizationPolicy::new(
                    CommandProfilePolicy::new(
                        store
                            .enable_shell_rules(vec![
                                r#"if { $request.origin | is '"user"' } { permit }"#.parse()?,
                            ])?
                            .profile(&Default::default())?,
                        vec![],
                        log.clone(),
                    ),
                    Context::default(),
                    sender,
                    scope.clone(),
                );
                policy.agent = Some(AgentCommandPolicy::new(
                    Default::default(),
                    store,
                    log.clone(),
                ));
                let exec = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_scope_context(context)
                .with_authorization_policy(Arc::new(policy));
                let preview = "safety preflight 'run-as agent { echo first }; echo second'"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&exec)
                    .await?;
                let output = tokio::time::timeout(
                    std::time::Duration::from_secs(10),
                    preview.invoke_with_variables(&exec, &ShellVariables::default()),
                )
                .await??;
                let report = output
                    .peek_facet()
                    .unwrap()
                    .get::<cloud_terrastodon_shell::SafetyPreflightReport>()?;
                assert_eq!(report.stages[1].decision, "Ask");
                assert_eq!(report.stages[2].decision, "Permit");
                assert!(prompts.try_recv().is_err());
                let approve = async {
                    let (prompt, reply) = prompts.recv().await.unwrap();
                    let caller = prompt.stages[0].0.effective_caller();
                    assert_eq!(caller.origin(), ExecutionOrigin::Agent);
                    assert_eq!(caller.notebook_id(), Some("book"));
                    assert_eq!(caller.chat_id(), None);
                    reply.send(prompt.submit(&log)?).unwrap();
                    eyre::Ok(())
                };
                let run = async {
                    let plan = "run-as agent { echo first }; echo second"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&exec)
                        .await?;
                    let result = plan
                        .invoke_with_variables_mut(&exec, &mut ShellVariables::default())
                        .await?;
                    assert_eq!(result.peek_facet().unwrap().as_str(), Some("second"));
                    eyre::Ok(())
                };
                tokio::time::timeout(std::time::Duration::from_secs(10), async {
                    let (a, b) = tokio::join!(approve, run);
                    a?;
                    b
                })
                .await?
            })
            .await
    }

    #[tokio::test]
    async fn eleventh_dispatch_waits_for_review_without_rerunning_earlier_rows() -> Result<()> {
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("workbook")
            .with_cell_id("cell")
            .with_new_cell_run("reviewed".into());
        let stage = "agent prompt set hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&ShellVariables::default())?
            .unwrap()
            .remove(0);
        let request = stage.to_decision_request(ExecutionOrigin::User, context);
        let log = OperationAuthorizationDecisionLog::in_memory();
        let mut initial = NotebookCellApproval::runtime(request.clone(), None, false);
        let draft = &mut initial.stages[0].2.as_mut().unwrap().permit;
        draft.scope =
            OperationAuthorizationScope::cell(&request.scope_context, request.origin, false)?;
        draft.max_uses = Some(10);
        initial.submit(&log)?;
        let (sender, mut prompts) = mpsc::unbounded_channel();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let policy = NotebookAuthorizationPolicy::new(
                    CommandProfilePolicy::new(CommandProfile::default(), Vec::new(), log.clone()),
                    Context::default(),
                    sender,
                    scope,
                );
                for _ in 0..10 {
                    assert!(matches!(
                        policy.inspect(&request).await?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                    assert!(matches!(
                        policy.evaluate(&request).await?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                }
                let review = async {
                    let (prompt, reply) = prompts.recv().await.unwrap();
                    assert_eq!(prompt.stages[0].0, request);
                    reply.send(prompt.submit(&log)?).unwrap();
                    eyre::Ok(())
                };
                tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    let (decision, result) = tokio::join!(policy.evaluate(&request), review);
                    result?;
                    assert!(matches!(
                        decision?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                    eyre::Ok(())
                })
                .await??;
                assert!(matches!(
                    log.inspect_at(&request, jiff::Timestamp::now())?,
                    OperationAuthorizationDecision::Ask(_)
                ));
                eyre::Ok(())
            })
            .await
    }
}
