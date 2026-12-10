use super::agent_chat_result_preview_format::AgentChatResultPreviewFormat;
use cloud_terrastodon_app::OutputFormat;

/// How an Agent Chat tool command card displays its parsed stage arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum AgentChatCommandViewMode {
    #[default]
    Cli,
    Tree,
    FacetPretty,
    Json,
}

impl AgentChatCommandViewMode {
    pub(super) const ALL: [Self; 4] = [Self::Cli, Self::Tree, Self::FacetPretty, Self::Json];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Cli => "CLI",
            Self::Tree => "Tree",
            Self::FacetPretty => "Facet Pretty",
            Self::Json => "JSON",
        }
    }

    pub(super) const fn preview_format(self) -> Option<AgentChatResultPreviewFormat> {
        match self {
            Self::Cli => None,
            Self::Tree => Some(AgentChatResultPreviewFormat::Tree),
            Self::FacetPretty => Some(AgentChatResultPreviewFormat::Output(
                OutputFormat::FacetPretty,
            )),
            Self::Json => Some(AgentChatResultPreviewFormat::Output(OutputFormat::Json)),
        }
    }
}
