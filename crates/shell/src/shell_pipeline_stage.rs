use crate::AgentShellStage;
use crate::ShellStageGlobalArgs;
use crate::shell_stage_command::ShellStageCommand;
use eyre::Result;
use eyre::eyre;

/// A parsed command paired with its approval representation before identity binding.
pub(crate) struct ShellPipelineStage {
    args: ShellStageCommand,
    approval: Option<AgentShellStage>,
    pub position: usize,
    pub command_path: String,
    pub global_args: ShellStageGlobalArgs,
}

impl ShellPipelineStage {
    pub(crate) fn parsed(
        args: ShellStageCommand,
        approval: Option<AgentShellStage>,
        position: usize,
        command_path: String,
        global_args: ShellStageGlobalArgs,
    ) -> Self {
        Self {
            args,
            approval,
            position,
            command_path,
            global_args,
        }
    }
    pub(crate) fn args(&self) -> &ShellStageCommand {
        &self.args
    }
    pub(crate) fn into_args(self) -> ShellStageCommand {
        self.args
    }
    pub(crate) fn inherit_row(
        &mut self,
        p: &cloud_terrastodon_execution::ValueProvenance,
    ) -> Result<()> {
        if let Some(stage) = &mut self.approval {
            stage.argument_provenance.insert(
                cloud_terrastodon_execution::FieldProvenancePath::parse("row")?,
                p.clone(),
            );
        }
        Ok(())
    }
    pub(crate) fn apply_globals(&mut self, globals: ShellStageGlobalArgs) {
        if let Some(stage) = &mut self.approval {
            stage.notes.extend(globals.notes());
            stage.global_args = globals.clone();
        }
        self.global_args = globals;
    }
    pub(crate) fn review_operand(
        &mut self,
        input: &cloud_terrastodon_app::CliOutput,
        review: AgentShellStage,
    ) -> Result<AgentShellStage> {
        self.args.bind_pipeline_input(input, review)
    }

    pub(crate) fn review(
        &self,
        caller: Option<crate::ShellRunAs>,
        rewrite: Option<&crate::pipeline_rewrite::PipelineRewrite>,
    ) -> Result<AgentShellStage> {
        let mut approval = self.approval()?.clone();
        approval.run_as = caller;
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
