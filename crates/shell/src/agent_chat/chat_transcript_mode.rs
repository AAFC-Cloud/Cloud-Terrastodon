use facet::Facet;

/// Representations of messages in the selected working context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(rename_all = "kebab-case")]
pub enum ChatTranscriptMode {
    Messages,
    #[default]
    Model,
    Local,
    Summaries,
    Shapes,
}
