use crate::PipelineInspection;
use crate::PipelineInspectionKind;

/// Replace the pipeline through `position` with the result of an inspection.
pub(crate) struct PipelineRewrite {
    pub position: usize,
    pub evaluate: PipelineInspection,
    pub kind: PipelineInspectionKind,
}
