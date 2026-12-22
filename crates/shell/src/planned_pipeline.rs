use crate::ShellPipelineShape;
use crate::pipeline_rewrite::PipelineRewrite;
use crate::shell_review_step::ShellReviewStep;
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
    /// Review the same nested stages that established the result shape.
    pub rows: BTreeMap<usize, Vec<Vec<ShellReviewStep>>>,
}

impl PlannedPipeline {
    pub fn rows_at(&self, position: usize) -> Option<&[Vec<ShellReviewStep>]> {
        self.rows.get(&position).map(Vec::as_slice)
    }
}
