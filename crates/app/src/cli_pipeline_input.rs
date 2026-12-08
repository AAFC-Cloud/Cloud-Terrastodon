use facet::Shape;

/// How the supplied arguments determine a command's use of pipeline input.
pub enum CliPipelineInput {
    Ignored,
    Forbidden,
    Required(&'static Shape),
}
