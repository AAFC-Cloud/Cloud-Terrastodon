use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::ShellInvocationApproval;
use eyre::Result;
use eyre::ensure;
use std::sync::Mutex;

/// Scopes per-call output-sharing overrides across initial and input-bound
/// pipeline approvals during one `shell_execute` invocation.
pub(super) struct AgentChatCallApproval<'a> {
    handler: &'a AgentChatToolHandler,
    output_sharing: Mutex<Option<AgentChatOutputSharingChoice>>,
}

impl<'a> AgentChatCallApproval<'a> {
    pub(super) fn new(
        handler: &'a AgentChatToolHandler,
        initial: Option<AgentChatOutputSharingChoice>,
    ) -> Self {
        Self {
            handler,
            output_sharing: Mutex::new(initial),
        }
    }

    pub(super) fn into_output_sharing(self) -> Option<AgentChatOutputSharingChoice> {
        self.output_sharing
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn merge_output_sharing(&self, next: Option<AgentChatOutputSharingChoice>) {
        let Some(next) = next else {
            return;
        };
        let mut guard = self
            .output_sharing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(match *guard {
            Some(current) => current.stricter(next),
            None => next,
        });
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
            let approval = self.handler.review_pipeline(stages, executor).await?;
            let Some(output_sharing) = approval else {
                ensure!(false, "Input-bound shell command denied");
                unreachable!();
            };
            self.merge_output_sharing(output_sharing);
            Ok(())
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
