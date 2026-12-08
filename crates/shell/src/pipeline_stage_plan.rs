use crate::PipelineInspectionKind;
use crate::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use teamy_cancellation::CancellationScope;

/// A deferred, effect-free computation using metadata and cancellation.
pub type PipelineInspection =
    Box<dyn FnOnce(&CancellationScope) -> Result<CliOutput> + Send + Sync>;

/// The work a command needs to produce its pipeline result.
pub enum PipelineStagePlan {
    Invoke {
        output_shape: Option<ShellPipelineShape>,
    },
    /// Replace the pipeline through this stage with an effect-free metadata result.
    Inspect {
        output_shape: ShellPipelineShape,
        evaluate: PipelineInspection,
        kind: PipelineInspectionKind,
    },
}
