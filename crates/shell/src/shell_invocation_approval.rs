use crate::AgentShellStage;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;

/// Review a concrete agent invocation whose target was supplied by the pipeline.
pub trait ShellInvocationApproval: Sync {
    fn approve<'a>(
        &'a self,
        stage: &'a AgentShellStage,
        operand: &'a CliOutput,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, ()>;

    /// Narrow the executor used to run one approved stage (for example, to attach
    /// the combined rule-engine and decision-log authorization policy after review).
    fn stage_executor(
        &self,
        _stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        Ok(executor.clone())
    }
}
