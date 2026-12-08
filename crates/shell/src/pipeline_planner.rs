use crate::PipelineInput;
use crate::PipelineStagePlan;
use eyre::Result;

/// Optional planning contract for a parsed command in a shell pipeline.
pub trait PipelinePlanner {
    /// Validate and propagate metadata using only the arguments and input shape.
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan>;
}
