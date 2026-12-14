use super::ChatReviewStage;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_stage_command::ShellStageCommand;
use crate::{
    CloudTerrastodonPreparedShellExpression, CloudTerrastodonShellExpression, ShellToolResults,
};
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::{Result, ensure};
use facet::Facet;

/// A concrete stage stopped before admission. Registered commands retain
/// individual arguments. Provider text remains data, never shell source.
#[derive(Clone, Debug, Facet)]
pub struct ChatBinding {
    pub index: usize,
    pub stage: ChatReviewStage,
    pub(super) arguments: Vec<String>,
}

impl std::fmt::Display for ChatBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Concrete stage {} requires approval", self.index + 1)
    }
}
impl std::error::Error for ChatBinding {}

impl ChatBinding {
    pub(super) async fn resume(
        &self,
        prepared: &mut CloudTerrastodonPreparedShellExpression,
        executor: &CloudTerrastodonExecutor,
        results: &ShellToolResults,
    ) -> Result<()> {
        let mut position = self.index;
        loop {
            let ShellExecutionPlan::Pipeline {
                commands,
                source,
                stage_count,
                following,
                ..
            } = &mut prepared.execution
            else {
                eyre::bail!("Expected a pipeline");
            };
            if position >= *stage_count {
                ensure!(!following.is_empty(), "Missing suspended statement");
                position -= *stage_count;
                let mut next = following.remove(0);
                let ShellExecutionPlan::Pipeline {
                    following: tail, ..
                } = &mut next.execution
                else {
                    eyre::bail!("Expected pipeline statement");
                };
                tail.append(following);
                prepared.execution = next.execution;
                continue;
            }
            let first = *stage_count - commands.len();
            ensure!(position >= first, "Suspended stage is no longer executable");
            commands.drain(..position - first);
            *source = ShellPipelineSource::Input(None);
            let original = &prepared.stages[self.index];
            ensure!(
                original.needs_pipeline_input,
                "Stage no longer accepts pipeline input"
            );
            let mut bound = match &mut commands[0] {
                ShellStageCommand::Foreign(call) => {
                    let [text] = self.arguments.as_slice() else {
                        eyre::bail!("Expected provider text");
                    };
                    call.bind_text(
                        &cloud_terrastodon_app::CliOutput::facet(text.clone()),
                        original,
                    )?
                }
                cmd => {
                    let parsed = CloudTerrastodonShellExpression::parse_command(
                        self.arguments.clone(),
                        position + 1,
                    )?;
                    let stage = parsed.approval()?.clone();
                    ensure!(
                        stage.command == original.command
                            && stage.operation_name == original.operation_name,
                        "Bound command changed"
                    );
                    *cmd = parsed.args;
                    stage
                }
            };
            bound.global_args = original.global_args.clone();
            commands[0]
                .prepare_stage(&mut bound, position + 1, executor, Some(results))
                .await?;
            prepared.stages[self.index] = bound;
            // Keep absolute indices for review. The executor uses the local
            // statement's stage range after all checks have passed.
            *stage_count = self.index + (*stage_count - position);
            return Ok(());
        }
    }
}
