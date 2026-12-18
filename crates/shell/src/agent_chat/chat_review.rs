use super::*;
use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule as Rule;
use crate::AgentApprovalStore;
use crate::AgentApprovalTarget;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonShellExpression;
use crate::ShellInvocationApproval;
use crate::ShellToolResults;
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
    result_index: usize,
    next_input: std::sync::atomic::AtomicUsize,
}

impl<'a> ChatReview<'a> {
    pub fn new(
        executor: &CloudTerrastodonExecutor,
        rules: &'a AgentApprovalStore,
        chat: &ChatSnapshot,
        call: &'a ChatToolCall,
    ) -> Result<Self> {
        let thread = chat.status.chat_id;
        let policy = chat.policy(rules)?;
        let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
            .for_job(executor.cancellation());
        let scope = chat
            .review_scope(call.id)
            .with_surface(ExpressionSurface::AgentChat);
        let mut executor = executor
            .clone()
            .with_caller(CallerPrincipal::AgentChat {
                chat_id: thread.to_string(),
            })
            .with_scope_context(scope);
        if policy.settings.read_only {
            executor = executor.with_read_only_policy();
        }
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
            result_index: chat
                .calls
                .iter()
                .position(|c| c.id == call.id)
                .ok_or_else(|| eyre!("Unknown call {}", call.id))?,
        })
    }
    fn evaluate(&self, stage: &AgentShellStage) -> Result<AgentShellStageEvaluation> {
        stage.evaluate_with_log(
            &self.policy,
            self.executor.scope_context(),
            Some(&self.log),
            Timestamp::now(),
        )
    }
    pub async fn prepare(
        &self,
        results: &ShellToolResults,
    ) -> Result<(
        CloudTerrastodonPreparedShellExpression,
        Vec<AgentShellStageEvaluation>,
    )> {
        ensure!(
            self.policy.rule(&AgentApprovalTarget::ShellTool) != Rule::Deny,
            "Shell tool is denied"
        );
        let mut expression = self
            .call
            .expression()?
            .parse::<CloudTerrastodonShellExpression>()?;
        // Reuse only host-issued identities. check() verifies the complete bound
        // request before dispatch, including the occurrence in proposal order.
        if !self.call.stages.is_empty() {
            let stages = expression.commands.iter_mut().chain(
                expression
                    .following_statements
                    .iter_mut()
                    .flat_map(|s| s.commands.iter_mut()),
            );
            for (index, stage) in stages.enumerate() {
                if let (Some(review), Some(saved)) =
                    (&mut stage.approval, self.call.stages.get(index))
                {
                    review.attempt_id = saved.review.stage.attempt_id;
                }
            }
        }
        let executor = self
            .executor
            .with_authorization_policy(Arc::new(self.policy.shell_rule_engine()?));
        let variables = results.variables.lock().await;
        let context = crate::CloudTerrastodonShellContext::agent_chat(true, false)
            .with(crate::ShellContextKind::ShellWorkspace);
        let mut prepared = expression
            .prepare_in(
                &executor,
                Some(results),
                Some(&variables),
                if self.policy.settings.read_only {
                    Some(AgentShellStage::require_read_only)
                } else {
                    None
                },
                context,
            )
            .await?;
        if let Some(binding) = &self.call.binding {
            binding.resume(&mut prepared, &executor, results).await?;
        }
        prepared.check_chat_access(&executor, self.rules)?;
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
        let mut ask = self.policy.rule(&AgentApprovalTarget::ShellTool) == Rule::Ask;
        for item in stages
            .iter()
            .skip(self.call.binding.as_ref().map_or(0, |b| b.index))
            .filter(|s| s.stage.will_execute && !s.stage.needs_pipeline_input)
        {
            match item.evaluation.effective_rule {
                Rule::Deny => {
                    eyre::bail!("Denied by command policy for {}", item.stage.command);
                }
                Rule::Ask => ask = true,
                Rule::Allow => {}
            }
        }
        Ok(ask)
    }
    fn issue_permit(&self, item: &AgentShellStageEvaluation) -> Result<()> {
        if item.evaluation.effective_rule == Rule::Allow
            && (!item.evaluation.matched_rule_ids.is_empty()
                || (item.evaluation.matched_permit.is_some()
                    && item.evaluation.matched_permit_uses.is_some()))
        {
            return Ok(());
        }
        let stage = &item.stage;
        let permit = OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: stage
                .decision_for_executor(&self.executor)
                .reviewed_file_grants(),
            granted_by: None,
            review_tx_id: None,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: stage.operation_name.clone(),
            granted_at: Timestamp::now(),
            grant_timespan: None,
            execution_timeout: None,
            max_uses: Some(1),
            scope: OperationAuthorizationScope::one_call(
                &stage.decision_for_executor(&self.executor),
            )?,
            argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                stage
                    .canonical_arguments
                    .clone()
                    .ok_or_else(|| eyre!("Missing canonical arguments for {}", stage.command))?,
            ),
            approved_subspace_snapshot: stage.subspace_snapshot(),
            rule_id: None,
            note: Some(format!("Approved {}", self.call.id)),
        };
        self.log.record_decision_for_request(
            &stage.decision_for_executor(&self.executor),
            OperationAuthorizationDecisionResponse::permit(permit),
        )?;
        Ok(())
    }
    pub async fn execute(
        &self,
        prepared: CloudTerrastodonPreparedShellExpression,
        stages: &[AgentShellStageEvaluation],
        results: &ShellToolResults,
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
                    || self.call.execution == ChatGate::Approved,
                "Execution requires approval"
            );
            // Dispatch must honor the selected limits, even if the grant has since expired.
            if !matches!(&self.call.review,Some(ChatReviewChoice::Run{granted,..}) if granted.contains(&index))
            {
                self.issue_permit(item)?;
            }
        }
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
            let mut variables = results.variables.lock().await;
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
                results.save_preview(self.call.id, &text)?;
            }
            results.insert_call(self.call.id, self.result_index, output)?;
            return Ok((super::chat_driver::hidden_notice(self.result_index), None));
        }
        let rendered = output
            .render(None, false, self.executor.cancellation())?
            .unwrap_or_default();
        ensure!(!output.is_failure(), "{rendered}");
        let cap = output.max_share_tokens();
        let index = self.result_index;
        results.save_preview(self.call.id, &rendered)?;
        results.insert_call(self.call.id, index, output)?;
        Ok((format!("Saved result {index}\n{rendered}"), cap))
    }
}

impl ShellInvocationApproval for ChatReview<'_> {
    fn approve<'b>(
        &'b self,
        stage: &'b AgentShellStage,
        operand_json: String,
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
                .find(|(_, s)| s.review.stage.needs_pipeline_input)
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
            let evaluation = stage.evaluate_with_log(
                &policy,
                self.executor.scope_context(),
                Some(&self.log),
                Timestamp::now(),
            )?;
            match evaluation.evaluation.effective_rule {
                Rule::Deny => {
                    eyre::bail!("Denied concrete command {}", stage.command);
                }
                Rule::Ask => {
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
                        operand_json: Some(operand_json),
                    }
                    .into());
                }
                Rule::Allow => {}
            }
            self.issue_permit(&evaluation)
        })
    }
    fn stage_executor(
        &self,
        _: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        let engine = self
            .rules
            .load()?
            .shell_rule_engine()?
            .with_decision_log(self.log.for_job(executor.cancellation()));
        Ok(executor.with_authorization_policy(Arc::new(engine)))
    }
}
