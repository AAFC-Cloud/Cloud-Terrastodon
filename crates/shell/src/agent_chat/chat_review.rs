use super::*;
use crate::{
    AgentApprovalPolicy, AgentApprovalRule as Rule, AgentApprovalStore, AgentApprovalTarget,
    AgentShellStage, AgentShellStageEvaluation, CloudTerrastodonPreparedShellExpression,
    CloudTerrastodonShellExpression, ShellInvocationApproval, ShellToolResults,
};
use cloud_terrastodon_execution::*;
use eyre::{Result, ensure, eyre};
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
}

impl<'a> ChatReview<'a> {
    pub fn new(
        executor: &CloudTerrastodonExecutor,
        rules: &'a AgentApprovalStore,
        chat: &ChatSnapshot,
        call: &'a ChatToolCall,
    ) -> Result<Self> {
        let thread = chat.status.chat_id;
        let policy = rules.load()?;
        let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
            .for_job(executor.cancellation());
        let scope = chat.review_scope(call.id);
        let mut executor = executor
            .with_origin(ExecutionOrigin::Agent)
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
        let prepared = expression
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
        prepared.ensure_chat_thread_access(Some(self.thread))?;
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
                && self.call.stages.iter().zip(stages).all(|(p, s)| {
                    let a = &p.review.stage;
                    let b = &s.stage;
                    p.arguments == b.canonical_arguments
                        && p.identity == b.resolved_scope
                        && p.effects == b.subspace_snapshot()
                        && a.command == b.command
                        && a.invocation == b.invocation
                        && a.will_execute == b.will_execute
                        && a.needs_pipeline_input == b.needs_pipeline_input
                }),
            "Invocation changed during review. Request fresh inference."
        );
        let mut ask = self.policy.rule(&AgentApprovalTarget::ShellTool) == Rule::Ask;
        for item in stages.iter().filter(|s| s.stage.will_execute) {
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
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: stage.operation_name.clone(),
            granted_at: Timestamp::now(),
            grant_timespan: None,
            execution_timeout: None,
            max_uses: Some(1),
            scope: OperationAuthorizationScope::ToolCall(self.call.id.to_string()),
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
        self.log
            .record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
        Ok(())
    }
    pub async fn execute(
        &self,
        prepared: CloudTerrastodonPreparedShellExpression,
        stages: &[AgentShellStageEvaluation],
        results: &ShellToolResults,
    ) -> Result<(String, Option<u64>)> {
        for (index, item) in stages
            .iter()
            .enumerate()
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
        let mut variables = results.variables.lock().await;
        let output = prepared
            .invoke_in(
                &self.executor,
                self.rules,
                crate::shell_variable_access::ShellVariableAccess::Writable(&mut variables),
                Some(self.thread),
                Some(self),
            )
            .await?;
        let rendered = output
            .render(None, false, self.executor.cancellation())?
            .unwrap_or_default();
        ensure!(!output.is_failure(), "{rendered}");
        let cap = output.max_share_tokens();
        let index = self.result_index;
        results.insert_call(self.call.id, index, output)?;
        Ok((format!("Saved result {index}\n{rendered}"), cap))
    }
}

impl ShellInvocationApproval for ChatReview<'_> {
    fn approve<'b>(
        &'b self,
        stage: &'b AgentShellStage,
        _: &'b CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'b, ()> {
        Box::pin(async move {
            let evaluation = self.evaluate(stage)?;
            ensure!(
                evaluation.evaluation.effective_rule == Rule::Allow,
                "Input-bound stage {} requires a separate concrete approval",
                stage.command
            );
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
