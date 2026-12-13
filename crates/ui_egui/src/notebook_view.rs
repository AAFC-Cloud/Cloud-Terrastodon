use crate::icons::ACCESS_CONTROL_ICON;
use crate::icons::AGENT_CHAT_ICON;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_shell::NotebookId;
use eframe::egui::ImageSource;
use facet::Facet;

/// Sub-blade selected when viewing a single persisted Notebook.
#[derive(Clone, Copy, Debug, Default, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum NotebookView {
    #[default]
    Editor,
    AgentChat,
    Permissions,
    History,
    Variables,
}

impl NotebookView {
    pub const ALL: [Self; 5] = [
        Self::Editor,
        Self::AgentChat,
        Self::Permissions,
        Self::History,
        Self::Variables,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Editor => "Editor",
            Self::AgentChat => "Agent Chat",
            Self::Permissions => "Permissions",
            Self::History => "History",
            Self::Variables => "Variables",
        }
    }

    pub(crate) fn icon(self) -> ImageSource<'static> {
        match self {
            Self::Editor => page_icon(PortalPage::Notebooks),
            Self::AgentChat => AGENT_CHAT_ICON,
            Self::Permissions => ACCESS_CONTROL_ICON,
            Self::History => page_icon(PortalPage::History),
            Self::Variables => page_icon(PortalPage::SelectedItems),
        }
    }

    pub(crate) fn target(self, id: NotebookId) -> PortalTabTarget {
        PortalTabTarget::Notebook { id, view: self }
    }
}
