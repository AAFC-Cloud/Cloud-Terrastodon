use super::ChatReviewStage;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ValueProvenance;
use std::sync::LazyLock;
use uuid::Uuid;
pub(super) static HOST: LazyLock<String> = LazyLock::new(|| Uuid::new_v4().to_string());
use crate::CloudTerrastodonPreparedShellExpression;
use crate::ShellToolResults;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_source::ShellPipelineSource;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// An operand stopped before admission. Stored text is only decoded as typed data.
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
    /// Retain pre-migration records for history. Resuming them requires a fresh review.
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub(super) arguments: Vec<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(super) operand_json: Option<String>,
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
            let handle = executor
                .live_handles()
                .resolve_live(id)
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
        let mut remaining = prepared.stages.len();
        loop {
            let ShellExecutionPlan::Pipeline {
                commands,
                source,
                following,
                ..
            } = &mut prepared.execution
            else {
                eyre::bail!("Expected a pipeline");
            };
            let width = remaining - following.iter().map(|p| p.stages().len()).sum::<usize>();
            if position >= width {
                ensure!(!following.is_empty(), "Missing suspended statement");
                position -= width;
                remaining -= width;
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
            let start = commands
                .iter()
                .position(|call| call.position() == position + 1)
                .ok_or_else(|| eyre::eyre!("Suspended stage is no longer executable"))?;
            let saved = self.stage.restored().stage;
            ensure!(
                saved
                    .pipeline_input
                    .as_ref()
                    .and_then(|p| p.resource.as_ref())
                    == self.pipeline_resource.as_ref()
                    && saved.pipeline_input.as_ref().map(|p| &p.provenance)
                        == self.pipeline_provenance.as_ref(),
                "Saved operand changed during review"
            );
            let encoded = self
                .operand_json
                .as_deref()
                .ok_or_else(|| eyre::eyre!("A legacy pending binding requires fresh review"))?;
            let call = &mut commands[start];
            call.resume(encoded, &saved, executor, results).await?;
            prepared.stages[self.index] = call.review().clone();
            commands.drain(..start);
            *source = ShellPipelineSource::Input(None);
            return Ok(());
        }
    }
}
