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
    pub(crate) fn review(
        &self,
        caller: &mut Option<crate::ShellRunAs>,
        rewrite: Option<&crate::pipeline_rewrite::PipelineRewrite>,
    ) -> Result<AgentShellStage> {
        let mut approval = self.approval()?.clone();
        approval.run_as = *caller;
        if let Some(crate::ShellCommand::RunAs(args)) = self.args.shell_command() {
            *caller = Some(args.identity);
        }
        approval.needs_pipeline_input = self.args.needs_pipeline_input();
        if let Some(rewrite) = rewrite {
            if self.position < rewrite.position {
                approval.will_execute = false;
            } else if self.position == rewrite.position {
                approval.require_effect_free_inspection()?;
                approval.notes.push(rewrite.kind.approval_note().to_owned());
            }
        }
        Ok(approval)
    }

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
