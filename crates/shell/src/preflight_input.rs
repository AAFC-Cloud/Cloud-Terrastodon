use crate::AgentShellStage;
use crate::pipeline_authorization::pipeline_input;
use crate::pipeline_behavior::PipelineBehavior;
use crate::pipeline_forward::PipelineForward;
use crate::stream_consumption::StreamConsumption;
use crate::stream_input_state::StreamInputState;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::PipelineInputAuthorization;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;

/// Possible inputs at one point in a non-executing walk. No alternatives means
/// no upstream stage. Unknown values are present and carry any known lineage.
/// A branch join must retain every possible producer, even when the other
/// branch yields ordinary data or passes through absent input.
#[derive(Default, Clone)]
pub(crate) struct PreflightInput {
    alternatives: Vec<PipelineInputAuthorization>,
    stream: StreamInputState,
}

impl PreflightInput {
    pub fn value(output: &CliOutput) -> Result<Self> {
        Ok(Self {
            alternatives: vec![pipeline_input(output)?],
            stream: StreamInputState::Source,
        })
    }

    pub fn producer(resource: ResourceDescriptor) -> Result<Self> {
        let mut value = Self::value(&CliOutput::none())?;
        value.alternatives[0].resource = Some(resource);
        Ok(value)
    }
    pub fn lineage(&self) -> ValueProvenance {
        self.alternatives
            .iter()
            .fold(ValueProvenance::new(), |p, v| p.join(&v.provenance))
    }
    pub fn bind_variable(&self, stage: &mut AgentShellStage, field: &str) -> Result<()> {
        let p = stage
            .argument_provenance
            .entry(cloud_terrastodon_execution::FieldProvenancePath::parse(
                field,
            )?)
            .or_default();
        *p = p.join(&self.lineage());
        for mut r in self.alternatives.iter().filter_map(|v| v.resource.clone()) {
            r.required_rights = vec![ResourceCapabilityRight::Read];
            if !stage.resources.contains(&r) {
                stage.resources.push(r);
            }
        }
        Ok(())
    }
    pub fn present(&self) -> bool {
        !self.alternatives.is_empty()
    }

    pub fn join(&mut self, other: Self) {
        for input in other.alternatives {
            if !self.alternatives.contains(&input) {
                self.alternatives.push(input);
            }
        }
        // Each nested pipeline completes its own queue before returning.
        self.stream = StreamInputState::Source;
    }

    pub fn under_condition(&mut self, condition: &Self) {
        for result in &mut self.alternatives {
            for input in &condition.alternatives {
                result.provenance = result.provenance.join(&input.provenance);
            }
            if result.provenance.has_hidden_content() {
                result.provenance = result.provenance.clone().mark_predicate_tainted();
                result.canonical_value = None;
                result.value_digest = None;
            }
        }
    }

    pub fn bind(
        &self,
        stage: &mut AgentShellStage,
        behavior: PipelineBehavior<'_>,
        last: bool,
    ) -> Result<Option<StreamConsumption>> {
        let mut consumption = None;
        let mut primary = None;
        let mut lineage = stage.lineage();
        for input in &self.alternatives {
            lineage = lineage.join(&input.provenance);
            let plan = StreamConsumption::plan(behavior, self.stream, last);
            stage.set_pipeline_input(input.clone(), plan);
            if input
                .resource
                .as_ref()
                .is_some_and(|r| r.kind == ResourceKind::LiveStreamHandle)
            {
                consumption = Some(plan);
            }
            if let Some(metadata) = stage.pipeline_input.take() {
                if primary
                    .as_ref()
                    .is_none_or(|p: &PipelineInputAuthorization| p.resource.is_none())
                {
                    primary = Some(metadata);
                } else if let Some(resource) = metadata.resource
                    && !primary
                        .as_ref()
                        .is_some_and(|p| p.resource.as_ref() == Some(&resource))
                    && !stage.resources.contains(&resource)
                {
                    stage.resources.push(resource);
                }
            }
        }
        if let Some(input) = &mut primary {
            input.provenance = lineage;
            if self.alternatives.len() > 1 || input.provenance.has_hidden_content() {
                input.canonical_value = None;
                if self.alternatives.len() > 1 {
                    input.value_digest = None;
                }
            }
        }
        stage.pipeline_input = primary;
        Ok(consumption)
    }

    pub fn forwarded(mut self, action: PipelineForward<'_>) -> Self {
        if matches!(action, PipelineForward::Store(_)) && self.stream == StreamInputState::Queued {
            self.stream = StreamInputState::Saving;
        }
        for input in &mut self.alternatives {
            input.provenance = action.provenance(input.provenance.clone());
            if input.provenance.has_hidden_content() {
                input.canonical_value = None;
            }
        }
        self
    }

    pub fn queued(mut self, stage: &AgentShellStage, behavior: PipelineBehavior<'_>) -> Self {
        if self.stream == StreamInputState::Source {
            self.stream = StreamInputState::Queued;
        }
        for input in &mut self.alternatives {
            input.provenance = behavior.provenance(input.provenance.join(&stage.lineage()));
            input.canonical_value = None;
            input.value_digest = None;
        }
        self
    }

    pub fn result(stage: &AgentShellStage, behavior: PipelineBehavior<'_>) -> Result<Self> {
        let lineage = behavior.provenance(stage.lineage());
        let mut result = Self::value(&CliOutput::none())?;
        let mut p = if behavior == PipelineBehavior::Disclose
            || (behavior == PipelineBehavior::Count
                && !lineage.lineage().any(|v| v.predicate_tainted))
        {
            lineage.declassified("preview")
        } else {
            lineage
        };
        if let Some(resource) = stage
            .pipeline_input
            .as_ref()
            .and_then(|v| v.resource.clone())
        {
            if resource.kind == ResourceKind::LiveStreamHandle {
                result.alternatives[0].resource = Some(resource);
            } else if !p.resources.contains(&resource) {
                p.resources.push(resource);
            }
        }
        result.alternatives[0].provenance = p;
        Ok(result)
    }
}
