use super::agent_chat_pipeline_review_outcome::AgentChatPipelineReviewOutcome;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::ShellInvocationApproval;
use eyre::Result;
use eyre::eyre;
use std::sync::Mutex;

/// Scopes per-call output-sharing overrides and deferred post-result permit reviews
/// across initial and input-bound pipeline approvals during one `shell_execute` invocation.
pub(super) struct AgentChatCallApproval<'a> {
    handler: &'a AgentChatToolHandler,
    outcome: Mutex<AgentChatPipelineReviewOutcome>,
}

impl<'a> AgentChatCallApproval<'a> {
    pub(super) fn new(
        handler: &'a AgentChatToolHandler,
        initial: AgentChatPipelineReviewOutcome,
    ) -> Self {
        Self {
            handler,
            outcome: Mutex::new(initial),
        }
    }

    pub(super) fn into_review_outcome(self) -> AgentChatPipelineReviewOutcome {
        self.outcome
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn merge_outcome(&self, next: AgentChatPipelineReviewOutcome) {
        let mut guard = self
            .outcome
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(next_sharing) = next.output_sharing {
            guard.output_sharing = Some(match guard.output_sharing {
                Some(current) => current.stricter(next_sharing),
                None => next_sharing,
            });
        }
        for stage in next.deferred_stages {
            if !guard.deferred_stages.iter().any(|existing| {
                existing.operation_name == stage.operation_name
                    && existing.invocation == stage.invocation
            }) {
                guard.deferred_stages.push(stage);
            }
        }
    }
}

impl ShellInvocationApproval for AgentChatCallApproval<'_> {
    fn approve<'b>(
        &'b self,
        stage: &'b AgentShellStage,
        executor: &'b CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'b, ()> {
        Box::pin(async move {
            let stages = std::slice::from_ref(stage);
            self.handler.check_rule_access(stages)?;
            match self.handler.review_pipeline(stages, executor).await? {
                Ok(outcome) => {
                    self.merge_outcome(outcome);
                    Ok(())
                }
                Err(Some(reason)) => Err(eyre!("Input-bound shell command denied: {reason}")),
                Err(None) => Err(eyre!("Input-bound shell command denied")),
            }
        })
    }

    fn stage_executor(
        &self,
        stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        self.handler.stage_executor_for_call(stage, executor)
    }
}
