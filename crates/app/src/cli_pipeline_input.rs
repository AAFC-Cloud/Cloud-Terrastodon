use facet::Shape;

/// How the supplied arguments determine a command's use of pipeline input.
pub enum CliPipelineInput {
    Ignored,
    Forbidden,
    /// The exact reflected field populated by the binding and the accepted operand type.
    Required {
        field: &'static str,
        shape: &'static Shape,
        restore: fn(&str) -> eyre::Result<crate::CliOutput>,
    },
}

impl CliPipelineInput {
    /// Replay a reviewed typed operand without interpreting it as shell syntax.
    pub fn required<T: facet::Facet<'static> + Send + Sync + 'static>(field: &'static str) -> Self {
        Self::Required {
            field,
            shape: T::SHAPE,
            restore: |json| Ok(crate::CliOutput::facet(facet_json::from_str::<T>(json)?)),
        }
    }
}
