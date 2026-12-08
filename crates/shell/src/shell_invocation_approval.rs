use crate::AgentShellStage;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;

/// Review a concrete agent invocation whose target was supplied by the pipeline.
pub trait ShellInvocationApproval: Sync {
    fn approve<'a>(
        &'a self,
        stage: &'a AgentShellStage,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, ()>;
}
