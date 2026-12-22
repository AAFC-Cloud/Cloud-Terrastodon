use super::ChatReviewStage;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ValueProvenance;
use std::sync::LazyLock;
use uuid::Uuid;
pub(super) static HOST: LazyLock<String> = LazyLock::new(|| Uuid::new_v4().to_string());
use crate::AgentApprovalStore;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::ShellToolResults;
use crate::prepared_shell_call::PreparedShellCall;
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
        rule_store: &AgentApprovalStore,
    ) -> Result<()> {
        if let Some(resource) = &self.pipeline_resource
            && resource.live_handle_id.is_some()
        {
            ensure!(
                self.host_instance_id.as_ref() == Some(&*HOST),
                "Live handle expired after host restart"
            );
            ensure!(
                executor.live_handles().verify_lease(resource),
                "Live handle revoked or generation changed"
            );
        }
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
        if saved.is_call() {
            ensure!(
                self.host_instance_id.as_ref() == Some(&*HOST),
                "The paused method receiver expired after host restart. Run the command again."
            );
        }
        let control = saved
            .argument_provenance
            .get("condition")
            .filter(|value| value.has_hidden_content());
        let (call, source) = Self::suspended_call(prepared, self.index, control)?;
        let receiver = call
            .resume(
                self.operand_json.as_deref(),
                &saved,
                executor,
                results,
                rule_store,
            )
            .await?;
        *source = ShellPipelineSource::Input(receiver.map(Box::new));
        Ok(())
    }

    /// Keep the flattened review order intact, including inactive branches.
    /// Only completed prefixes move to metadata, at their own nesting level.
    fn suspended_call<'a>(
        prepared: &'a mut CloudTerrastodonPreparedShellExpression,
        mut position: usize,
        control: Option<&ValueProvenance>,
    ) -> Result<(&'a mut PreparedShellCall, &'a mut ShellPipelineSource)> {
        let original = prepared.stages();
        let mut remaining = original.len();
        ensure!(position < remaining, "Missing suspended stage");
        let width = loop {
            let ShellExecutionPlan::Pipeline { following, .. } = &mut prepared.execution else {
                eyre::bail!("Expected a pipeline");
            };
            let width = remaining - following.iter().map(|p| p.stages().len()).sum::<usize>();
            if position < width {
                break width;
            }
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
        };
        let ShellExecutionPlan::Pipeline {
            commands, source, ..
        } = &mut prepared.execution
        else {
            eyre::bail!("Missing suspended pipeline");
        };
        let mut offset = width
            - commands
                .iter()
                .map(|c| 1 + c.children().map(|p| p.stages().len()).sum::<usize>())
                .sum::<usize>();
        let start = commands
            .iter()
            .position(|call| {
                let end = offset + 1 + call.children().map(|p| p.stages().len()).sum::<usize>();
                if position < end {
                    return true;
                }
                offset = end;
                false
            })
            .ok_or_else(|| eyre::eyre!("Suspended stage is no longer executable"))?;
        ensure!(position >= offset, "Cannot resume an inspection prefix");
        prepared.metadata = original[..original.len() - remaining + offset].to_vec();
        commands.drain(..start);
        let call = &mut commands[0];
        // The chosen predicate is never executed twice. Restore its restrictions
        // on the active path only. Remaining calls inherit them at dispatch.
        if let Some(control) = control {
            call.restore_control(control)?;
        }
        if position == offset {
            return Ok((call, source));
        }
        position -= offset + 1;
        for (index, child) in call.children_mut().enumerate() {
            let width = child.stages().len();
            if position < width {
                *source = ShellPipelineSource::ResumeChild(index);
                return Self::suspended_call(child, position, control);
            }
            position -= width;
        }
        eyre::bail!("Missing suspended child");
    }
}
