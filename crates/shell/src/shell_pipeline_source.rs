use crate::PipelineInspection;
use cloud_terrastodon_app::CliOutput;

/// The value available to the first remaining command in a prepared pipeline.
pub(crate) enum ShellPipelineSource {
    Input(Option<Box<CliOutput>>),
    Inspection(PipelineInspection),
}
