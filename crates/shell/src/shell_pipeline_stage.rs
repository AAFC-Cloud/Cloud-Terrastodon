use crate::AgentShellStage;
use crate::CallCommand;
use crate::ShellCommand;
use crate::ShellStageGlobalArgs;
use crate::pipeline_rewrite::PipelineRewrite;
use crate::planned_pipeline::PlannedPipeline;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_execution::FieldProvenancePath;
use cloud_terrastodon_execution::ValueProvenance;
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
        mut approval: Option<AgentShellStage>,
        position: usize,
        command_path: String,
        global_args: ShellStageGlobalArgs,
    ) -> Self {
        // A custom CLI leaf may also stream for a particular set of arguments.
        if let (ShellStageCommand::Registered(leaf), Some(stage)) = (&args, &mut approval) {
            stage.streams_rows |= leaf.streams_rows();
        }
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
    pub(crate) fn inherit_row(&mut self, provenance: &ValueProvenance) -> Result<()> {
        self.args.check_logging(provenance.has_hidden_content())?;
        if let Some(stage) = &mut self.approval {
            let entry = stage
                .argument_provenance
                .entry(FieldProvenancePath::parse("row")?)
                .or_default();
            *entry = entry.join(provenance);
        }
        self.args.children()?;
        if let ShellStageCommand::Shell(_, _, children) = &mut self.args
            && let Some(children) = children.get_mut()
        {
            for expression in children.expressions_mut() {
                expression.inherit_row(provenance)?;
            }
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
        plan: Option<&PlannedPipeline>,
    ) -> Result<AgentShellStage> {
        let mut approval = self.approval()?.clone();
        approval.run_as = caller;
        approval.needs_pipeline_input = self.args.needs_pipeline_input();
        if let Some(ShellCommand::Call(_)) = self.args.shell_command() {
            match plan.and_then(|p| p.methods.get(&self.position)) {
                Some(function) => {
                    approval.invocation_plan = Some(CallCommand::invocation_plan(function))
                }
                None => approval.needs_pipeline_input = true,
            }
        }
        if let Some(rewrite) = plan.and_then(|p| p.rewrite.as_ref()) {
            if self.position < rewrite.position() {
                approval.will_execute = false;
            } else if let PipelineRewrite::Inspect { position, kind, .. } = rewrite
                && self.position == *position
            {
                approval.require_effect_free_inspection()?;
                approval.notes.push(kind.approval_note().to_owned());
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
