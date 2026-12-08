use crate::ShellPipelineShape;

/// The input available to a pipeline stage during planning.
pub enum PipelineInput {
    Absent,
    /// A runtime value will be available, but its shape is unknown during planning.
    UnknownShape,
    KnownShape(ShellPipelineShape),
}

impl PipelineInput {
    pub fn is_present(&self) -> bool {
        !matches!(self, Self::Absent)
    }

    pub fn into_known_shape(self) -> Option<ShellPipelineShape> {
        match self {
            Self::KnownShape(shape) => Some(shape),
            Self::Absent | Self::UnknownShape => None,
        }
    }

    /// A preceding stage provides a value even when its output shape is unknown.
    pub(crate) fn from_output_shape(shape: Option<ShellPipelineShape>) -> Self {
        match shape {
            Some(shape) => Self::KnownShape(shape),
            None => Self::UnknownShape,
        }
    }
}
