use crate::ShellPipelineShape;
use crate::pipeline_rewrite::PipelineRewrite;
use cloud_terrastodon_registry::PureFunction;
use std::collections::BTreeMap;

/// One pass through the pipeline with the current variable and input shapes.
/// Keep the selected registrations with this plan, never on a cached expression
/// that might later be evaluated with different receiver types.
#[derive(Default)]
pub(crate) struct PlannedPipeline {
    pub rewrite: Option<PipelineRewrite>,
    pub output_shape: Option<ShellPipelineShape>,
    /// One-based stage position. An absent target for a call needs a live receiver.
    pub methods: BTreeMap<usize, &'static PureFunction>,
}
