use crate::icons::ACCESS_CONTROL_ICON;
use crate::icons::AGENT_CHAT_ICON;
use eframe::egui::ImageSource;
use eframe::egui::include_image;
use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum ChatView {
    Conversation,
    Drafts,
    History,
    Permissions,
    Settings,
    Limits,
}

impl ChatView {
    // Model context is a mode of the Conversation view.
    pub(crate) const NAVIGATION: [Self; 5] = [
        Self::Conversation,
        Self::Drafts,
        Self::Permissions,
        Self::Settings,
        Self::Limits,
    ];

    pub(crate) fn icon(self) -> ImageSource<'static> {
        match self {
            Self::Conversation | Self::History => AGENT_CHAT_ICON,
            Self::Drafts => include_image!("../assets/logs.svg"),
            Self::Permissions => ACCESS_CONTROL_ICON,
            Self::Settings => include_image!("../assets/settings.svg"),
            Self::Limits => include_image!("../assets/limits.svg"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Conversation => "Conversation",
            Self::Drafts => "Drafts",
            Self::History => "Model context",
            Self::Permissions => "Permissions",
            Self::Settings => "Settings",
            Self::Limits => "Limits",
        }
    }
}
