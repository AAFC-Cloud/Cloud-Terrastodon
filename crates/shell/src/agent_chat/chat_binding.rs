use super::ChatReviewStage;
use crate::pipeline_authorization::HANDLES;
use cloud_terrastodon_execution::{ResourceDescriptor, ValueProvenance};
use std::sync::LazyLock;
use uuid::Uuid;
pub(super) static HOST: LazyLock<String> = LazyLock::new(|| Uuid::new_v4().to_string());
use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonShellExpression;
use crate::ShellToolResults;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// A concrete stage stopped before admission. Registered commands retain
/// individual arguments. Provider text remains data, never shell source.
#[derive(Clone, Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ChatBinding {
    #[facet(default)]
    pub pipeline_provenance: Option<ValueProvenance>,
    #[facet(default)]
    pub pipeline_resource: Option<ResourceDescriptor>,
    #[facet(default)]
    pub host_instance_id: Option<String>,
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
        if let Some(resource) = &self.pipeline_resource
            && let Some(id) = resource.live_handle_id
        {
            ensure!(
                self.host_instance_id.as_ref() == Some(&*HOST),
                "Live handle expired after host restart"
            );
            let handle = HANDLES
                .lock()
                .map_err(|_| eyre::eyre!("Handle registry unavailable"))?
                .get(&id)
                .and_then(std::sync::Weak::upgrade)
                .ok_or_else(|| eyre::eyre!("Live handle expired"))?;
            let current = handle.descriptor();
            ensure!(
                !resource.revoked
                    && !current.revoked
                    && current.generation == resource.generation
                    && current.live_handle_id == Some(id)
                    && current.owner == resource.owner
                    && current.id == resource.id
                    && current.kind == resource.kind,
                "Live handle revoked or generation changed"
            );
        }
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
            let original = prepared
                .stages
                .get(self.index)
                .ok_or_else(|| eyre::eyre!("Suspended stage {} is missing", self.index))?;
            ensure!(
                original.needs_pipeline_input,
                "Stage no longer accepts pipeline input"
            );
            let Some(command) = commands.first_mut() else {
                eyre::bail!("Missing suspended command");
            };
            let mut bound = match command {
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
            let saved = &self.stage.review.stage;
            bound
                .argument_provenance
                .extend(saved.argument_provenance.clone());
            bound.pipeline_input = saved.pipeline_input.clone();
            if let Some(provenance) = &self.pipeline_provenance {
                let pipeline = bound.pipeline_input.get_or_insert_with(|| {
                    crate::pipeline_authorization::pipeline_input(
                        &cloud_terrastodon_app::CliOutput::none(),
                    )
                });
                pipeline.provenance = pipeline.provenance.join(provenance);
                pipeline.resource = self.pipeline_resource.clone();
            }
            let Some(command) = commands.first_mut() else {
                eyre::bail!("Missing suspended command");
            };
            command
                .prepare_stage(&mut bound, position + 1, executor, Some(results))
                .await?;
            let Some(original) = prepared.stages.get_mut(self.index) else {
                eyre::bail!("Suspended stage {} is missing", self.index);
            };
            *original = bound;
            // Keep absolute indices for review. The executor uses the local
            // statement's stage range after all checks have passed.
            *stage_count = self.index + (*stage_count - position);
            return Ok(());
        }
    }
}
