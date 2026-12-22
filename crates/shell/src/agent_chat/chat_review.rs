use super::*;
use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule as Rule;
use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonShellExpression;
use crate::ShellInvocationApproval;
use crate::ShellToolResults;
use crate::shell_scope_analyzer::ShellScopeAnalyzer;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::*;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::sync::Arc;

pub(super) struct ChatReview<'a> {
    pub executor: CloudTerrastodonExecutor,
    pub rules: &'a AgentApprovalStore,
    pub policy: AgentApprovalPolicy,
    pub log: OperationAuthorizationDecisionLog,
    pub call: &'a ChatToolCall,
    pub thread: crate::AgentChatThreadId,
    results: &'a ShellToolResults,
    result_index: usize,
    next_input: std::sync::atomic::AtomicUsize,
}

impl<'a> ChatReview<'a> {
    pub fn new(
        executor: &CloudTerrastodonExecutor,
        rules: &'a AgentApprovalStore,
        chat: &ChatSnapshot,
        call: &'a ChatToolCall,
        results: &'a ShellToolResults,
    ) -> Result<Self> {
        let thread = chat.status.chat_id;
        let policy = chat.policy(rules)?;
        let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
            .for_job(executor.cancellation());
        let scope = chat
            .review_scope(call.id)
            .with_surface(ExpressionSurface::AgentChat);
        let executor =
            executor
                .with_scope_context(scope.clone())
                .with_caller(CallerPrincipal::AgentChat {
                    chat_id: thread.to_string(),
                });
        ensure!(
            executor.caller()
                == &CallerPrincipal::AgentChat {
                    chat_id: thread.to_string()
                }
                && executor.scope_context() == &scope,
            "Cannot assume a different chat identity"
        );
        Ok(Self {
            executor,
            rules,
            policy,
            log,
            call,
            thread,
            // Number by durable proposal order, even after a host restart.
            next_input: std::sync::atomic::AtomicUsize::new(
                call.binding.as_ref().map_or(0, |b| b.index + 1),
            ),
            results,
            result_index: chat
                .calls
                .iter()
                .position(|c| c.id == call.id)
                .ok_or_else(|| eyre!("Unknown call {}", call.id))?,
        })
    }
    fn evaluate(&self, stage: &AgentShellStage) -> Result<AgentShellStageEvaluation> {
        stage.evaluate_with_history(
            &self.policy,
            self.executor.scope_context(),
            Some(&self.log),
            Timestamp::now(),
            Some(&self.rules.history()),
        )
    }
    pub async fn prepare(
        &self,
    ) -> Result<(
        CloudTerrastodonPreparedShellExpression,
        Vec<AgentShellStageEvaluation>,
    )> {
        let expression = self
            .call
            .expression()?
            .parse::<CloudTerrastodonShellExpression>()?;
        let executor = self
            .executor
            .with_authorization_policy(Arc::new(self.policy.shell_rule_engine()?));
        let variables = self.results.variables.lock().await;
        let context = crate::CloudTerrastodonShellContext::agent_chat(true, false)
            .with(crate::ShellContextKind::ShellWorkspace);
        let mut prepared = expression
            .prepare_statement(
                &executor,
                Some(self.results),
                Some(&variables),
                None,
                context,
                None,
                false,
                self.rules,
            )
            .await?;
        if !self.call.stages.is_empty() {
            prepared.restore_attempts(self.call.stages.iter().map(|s| &s.review.stage))?;
        }
        if let Some(binding) = &self.call.binding {
            // Inspect the approved operand with the same profile and decision
            // log as dispatch. The proposal rules alone cannot see its file
            // grant. Inspection leaves the single use for the actual open.
            let inspection = if self.call.execution == ChatGate::Approved {
                self.stage_executor(&binding.stage.restored().stage, &self.executor)?
            } else {
                executor.clone()
            };
            binding
                .resume(&mut prepared, &inspection, self.results, self.rules)
                .await?;
        }
        // On resume only the remaining commands read the current workspace. The
        // completed prefix may have consumed variables that no longer exist.
        ShellScopeAnalyzer::new(Some(&variables)).analyze_prepared(&prepared)?;
        prepared.check_chat_access(&executor, self.rules, Some(self.policy.active_profile_id()))?;
        let evaluations = prepared
            .stages()
            .iter()
            .map(|s| self.evaluate(s))
            .collect::<Result<Vec<_>>>()?;
        Ok((prepared, evaluations))
    }
    pub fn check(&self, stages: &[AgentShellStageEvaluation]) -> Result<bool> {
        ensure!(
            self.call.stages.len() == stages.len()
                && self
                    .call
                    .stages
                    .iter()
                    .zip(stages)
                    .skip(self.call.binding.as_ref().map_or(0, |b| b.index))
                    .all(|(p, s)| {
                        let a = &p.review.stage;
                        let b = &s.stage;
                        p.arguments == b.canonical_arguments
                            && p.identity == b.resolved_scope
                            && p.effects == b.subspace_snapshot()
                            && a.command == b.command
                            && a.run_as == b.run_as
                            && a.attempt_id == b.attempt_id
                            && a.operation_name == b.operation_name
                            && a.resources == b.resources
                            && a.pipeline_input == b.pipeline_input
                            && a.argument_provenance == b.argument_provenance
                            && a.global_args == b.global_args
                            && a.invocation == b.invocation
                            && a.will_execute == b.will_execute
                            && a.needs_pipeline_input == b.needs_pipeline_input
                    }),
            "Invocation changed during review. Request fresh inference."
        );
        let mut ask = false;
        for item in stages
            .iter()
            .skip(self.call.binding.as_ref().map_or(0, |b| b.index))
            .filter(|s| s.stage.will_execute && !s.stage.needs_pipeline_input)
        {
            match item.evaluation.effective_rule {
                Rule::Deny => {
                    eyre::bail!(
                        "Denied by command policy for {}. {}",
                        item.stage.command,
                        item.evaluation
                            .decision_reason
                            .as_deref()
                            .unwrap_or("No reason supplied")
                    );
                }
                Rule::Ask => ask = true,
                Rule::Allow => {}
            }
        }
        Ok(ask)
    }

    pub async fn execute(
        &self,
        prepared: CloudTerrastodonPreparedShellExpression,
        stages: &[AgentShellStageEvaluation],
        host: Option<&dyn ChatHost>,
    ) -> Result<(String, Option<u64>)> {
        for (index, item) in stages
            .iter()
            .enumerate()
            .skip(self.call.binding.as_ref().map_or(0, |b| b.index))
            .filter(|(_, s)| s.stage.will_execute && !s.stage.needs_pipeline_input)
        {
            ensure!(
                item.evaluation.effective_rule == Rule::Allow
                    || (item.evaluation.effective_rule == Rule::Ask
                        && matches!(&self.call.review,Some(ChatReviewChoice::Run{granted,..}) if granted.contains(&index))),
                "Execution requires approval for stage {}",
                index + 1
            );
        }
        // Any resumed operand is now owned by the verified prepared pipeline.
        self.results.release_receiver()?;
        let output = if let Some(sign_in) = prepared.agent_account_sign_in() {
            let stage = &stages[0].stage;
            let executor = self.stage_executor(stage, &self.executor)?;
            let request = stage.decision_for_executor(&executor);
            executor.evaluate_authorization_request(&request).await?;
            host.ok_or_else(|| eyre!("Open the chat in egui to sign in"))?
                .sign_in(sign_in)
                .await?;
            cloud_terrastodon_app::CliOutput::facet(String::from(
                "Sign-in started. Ask the user to complete it in the app or browser and confirm before retrying.",
            ))
        } else {
            let mut variables = self.results.variables.lock().await;
            variables.rule_profile = self.rules.chats().snapshot(self.thread)?.status.profile;
            prepared
                .invoke_in(
                    &self.executor,
                    self.rules,
                    crate::shell_variable_access::ShellVariableAccess::Writable(&mut variables),
                    Some(self.thread),
                    Some(self),
                )
                .await?
        };
        if output.provenance().has_hidden_content() {
            ensure!(!output.is_failure(), "Hidden pipeline operation failed");
            if let Ok(Some(text)) = output.render(None, false, self.executor.cancellation()) {
                self.results.save_preview(self.call.id, &text)?;
            }
            self.results
                .insert_call(self.call.id, self.result_index, output)?;
            return Ok((super::chat_driver::hidden_notice(self.result_index), None));
        }
        let rendered = output
            .render(None, false, self.executor.cancellation())?
            .unwrap_or_default();
        ensure!(!output.is_failure(), "{rendered}");
        let cap = output.max_share_tokens();
        let index = self.result_index;
        self.results.save_preview(self.call.id, &rendered)?;
        self.results.insert_call(self.call.id, index, output)?;
        Ok((format!("Saved result {index}\n{rendered}"), cap))
    }
}

impl ShellInvocationApproval for ChatReview<'_> {
    fn approve<'b>(
        &'b self,
        stage: &'b AgentShellStage,
        operand: &'b CliOutput,
        _: &'b CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'b, ()> {
        Box::pin(async move {
            use std::sync::atomic::Ordering;
            let start = self.next_input.load(Ordering::Relaxed);
            let index = self
                .call
                .stages
                .iter()
                .enumerate()
                .skip(start)
                .find(|(_, s)| {
                    s.review.stage.needs_pipeline_input
                        && s.review.stage.attempt_id == stage.attempt_id
                })
                .map(|(i, _)| i)
                .ok_or_else(|| eyre!("Unplanned concrete input"))?;
            self.next_input.store(index + 1, Ordering::Relaxed);
            ensure!(
                self.call.stages[index].review.stage.command == stage.command,
                "Unexpected input-bound command"
            );
            let policy = self
                .rules
                .chats()
                .snapshot(self.thread)?
                .policy(self.rules)?;
            let evaluation = stage.evaluate_with_history(
                &policy,
                self.executor.scope_context(),
                Some(&self.log),
                Timestamp::now(),
                Some(&self.rules.history()),
            )?;
            // Keep the concrete method on the durable stage even when a rule
            // decides immediately. Disclosure is evaluated against it later.
            match evaluation.evaluation.effective_rule {
                Rule::Deny if !stage.is_call() => {
                    eyre::bail!("Denied concrete command {}", stage.command);
                }
                Rule::Allow if !stage.is_call() => {}
                Rule::Ask | Rule::Deny | Rule::Allow => {
                    let operand_json = if stage.is_call() {
                        let attempt = stage
                            .attempt_id
                            .ok_or_else(|| eyre!("Missing method attempt"))?;
                        if evaluation.evaluation.effective_rule != Rule::Deny {
                            self.results.pause_receiver(attempt, operand)?;
                        }
                        None
                    } else {
                        let value = operand
                            .peek_facet()
                            .ok_or_else(|| eyre!("Missing bound operand"))?;
                        Some(facet_json::peek_to_string(value.innermost_peek())?)
                    };
                    return Err(ChatBinding {
                        pipeline_provenance: stage
                            .pipeline_input
                            .as_ref()
                            .map(|p| p.provenance.clone()),
                        pipeline_resource: stage
                            .pipeline_input
                            .as_ref()
                            .and_then(|p| p.resource.clone()),
                        host_instance_id: Some(super::chat_binding::HOST.clone()),
                        index,
                        stage: evaluation.into(),
                        arguments: Vec::new(),
                        operand_json,
                    }
                    .into());
                }
            }
            Ok(())
        })
    }
    fn stage_executor(
        &self,
        _stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        use crate::CommandProfilePolicy;
        let chat = self.rules.chats().snapshot(self.thread)?;
        let policy = self.rules.load()?;
        let engine = CommandProfilePolicy::for_agent(
            &chat.status.profile,
            &policy,
            self.log.for_job(executor.cancellation()),
        )?;
        Ok(executor.with_authorization_policy(Arc::new(engine)))
    }
}
