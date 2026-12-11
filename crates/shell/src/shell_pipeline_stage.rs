use crate::AgentShellStage;
use crate::ShellStageGlobalArgs;
use crate::shell_stage_command::ShellStageCommand;
use eyre::Result;
use eyre::eyre;

/// A parsed command paired with its approval representation before identity binding.
pub(crate) struct ShellPipelineStage {
    pub args: ShellStageCommand,
    pub approval: Option<AgentShellStage>,
    pub position: usize,
    pub command_path: String,
    pub global_args: ShellStageGlobalArgs,
}

impl ShellPipelineStage {
    pub fn approval(&self) -> Result<&AgentShellStage> {
        self.approval.as_ref().ok_or_else(|| {
            eyre!(
                "Shell stage {} (`{}`) is not registered for the shell",
                self.position,
                self.command_path,
            )
        })
    }
}
