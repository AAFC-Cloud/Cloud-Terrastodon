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
        let mut executor =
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
        let expression = self
            .call
            .expression()?
            .parse::<CloudTerrastodonShellExpression>()?;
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
                .resume(&mut prepared, &inspection, results, self.rules)
                .await?;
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
                    || (item.evaluation.effective_rule == Rule::Ask
                        && matches!(&self.call.review,Some(ChatReviewChoice::Run{granted,..}) if granted.contains(&index))),
                "Execution requires approval for stage {}",
                index + 1
            );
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
            Ok(())
        })
    }
    fn stage_executor(
        &self,
        stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        use crate::CommandProfile;
        use crate::CommandProfilePolicy;
        use crate::ShellRuleEntry;
        use crate::ShellRuleExpression;
        let policy = self
            .rules
            .chats()
            .snapshot(self.thread)?
            .policy(self.rules)?;
        ensure!(
            policy.rule(&AgentApprovalTarget::ShellTool) != Rule::Deny,
            "Shell tool is denied"
        );
        let id = policy
            .chat_profile
            .as_ref()
            .ok_or_else(|| eyre!("Missing chat profile"))?;
        let mut profile =
            CommandProfile::resolve_built_in(id)?.ok_or_else(|| eyre!("Unknown chat profile"))?;
        if id.as_str() == crate::CommandProfileId::BUILT_IN_MANUAL
            && policy.reads_until.is_some_and(|end| Timestamp::now() < end)
            && stage.subspace_snapshot().has_effects()
        {
            profile.read_only_subspaces_permitted = true;
        }
        if policy.configured_rule(&AgentApprovalTarget::Command(stage.command.clone()))
            == Rule::Allow
        {
            profile.rules.push(ShellRuleEntry {
                id: "chat-command-default".parse()?,
                expression: ShellRuleExpression::for_operation_decision(
                    &stage.operation_name,
                    None,
                    Rule::Allow,
                )?,
            });
        }
        let engine = CommandProfilePolicy::for_agent(
            profile,
            &policy,
            self.log.for_job(executor.cancellation()),
        )?;
        Ok(executor.with_authorization_policy(Arc::new(engine)))
    }
}
