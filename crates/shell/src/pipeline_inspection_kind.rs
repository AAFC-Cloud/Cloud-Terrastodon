/// The source of the metadata returned by a pipeline inspection.
#[derive(Clone, Copy)]
pub enum PipelineInspectionKind {
    PipelineOutput,
    RegisteredType,
    ShapeCatalogue,
}

impl PipelineInspectionKind {
    pub(crate) fn approval_note(self) -> &'static str {
        match self {
            Self::PipelineOutput => {
                "Inspects the pipeline's result type without running the preceding commands."
            }
            Self::RegisteredType => "Inspects the named type's registered schema.",
            Self::ShapeCatalogue => "Lists the linked Facet shape catalogue.",
        }
    }
}
