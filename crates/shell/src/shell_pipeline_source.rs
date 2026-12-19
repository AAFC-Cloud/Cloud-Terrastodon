use crate::PipelineInspection;
use cloud_terrastodon_app::CliOutput;

/// The value available to the first remaining command in a prepared pipeline.
pub(crate) enum ShellPipelineSource {
    Input(Option<Box<CliOutput>>),
    Inspection(PipelineInspection),
    /// The first control-flow command has already been admitted. Continue its
    /// suspended child without replaying a condition or a completed sibling.
    ResumeChild(usize),
}
