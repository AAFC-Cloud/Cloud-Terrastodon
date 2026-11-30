use crate::AgentShellCommand;
use crate::CloudTerrastodonStandaloneShellArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::eyre;

/// A shell expression with its account selectors resolved for review.
pub struct CloudTerrastodonPreparedShellExpression {
    pub(crate) commands: Vec<CloudTerrastodonStandaloneShellArgs>,
    pub(crate) agent_commands: Vec<&'static AgentShellCommand>,
    pub(crate) approval_summary: String,
    pub(crate) needs_work_cache: bool,
}

impl CloudTerrastodonPreparedShellExpression {
    pub fn agent_commands(&self) -> &[&'static AgentShellCommand] {
        &self.agent_commands
    }

    pub fn approval_summary(&self) -> &str {
        &self.approval_summary
    }

    pub fn needs_work_cache(&self) -> bool {
        self.needs_work_cache
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let mut input = None;
        for command in self.commands {
            executor.cancellation().bail_if_cancelled()?;
            let output = command.invoke(executor, input).await?;
            if output.is_failure() {
                // Keep the failing command's output and deferred error for emission.
                return Ok(output);
            }
            input = Some(output);
        }
        input.ok_or_else(|| eyre!("the shell pipeline contained no commands"))
    }
}
