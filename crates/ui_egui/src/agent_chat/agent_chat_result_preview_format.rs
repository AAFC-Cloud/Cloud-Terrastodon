use crate::resource_output::format_label;
use cloud_terrastodon_app::OutputFormat;

/// How to display a tool result during review or in the transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentChatResultPreviewFormat {
    ModelInput,
    Table,
    Tree,
    Output(OutputFormat),
}

impl AgentChatResultPreviewFormat {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::ModelInput => "Sent to model",
            Self::Table => "Rich",
            Self::Tree => "Tree",
            Self::Output(format) => format_label(format),
        }
    }
}
