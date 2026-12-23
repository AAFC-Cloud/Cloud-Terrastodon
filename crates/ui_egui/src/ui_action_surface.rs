use crate::ui_action_descriptor::UiActionDescriptor;
use crate::ui_action_id::UiActionId;
use crate::ui_strings::UiStrings;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Declarative surface grouping customizable actions rendered inline and/or in context menus.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Facet)]
#[repr(u8)]
pub enum UiActionSurface {
    BrowserToolbar,
    StatusBar,
    ChatMessageBubble,
}

impl UiActionSurface {
    pub const ALL: [Self; 3] = [
        Self::BrowserToolbar,
        Self::StatusBar,
        Self::ChatMessageBubble,
    ];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::BrowserToolbar => "browser-toolbar",
            Self::StatusBar => "status-bar",
            Self::ChatMessageBubble => "chat-message-bubble",
        }
    }

    #[must_use]
    pub const fn label(self, strings: &UiStrings) -> &'static str {
        match self {
            Self::BrowserToolbar => strings.surface_browser_toolbar,
            Self::StatusBar => strings.surface_status_bar,
            Self::ChatMessageBubble => strings.surface_chat_bubble,
        }
    }

    /// Return the static declarative list of actions belonging to this surface.
    #[must_use]
    pub fn actions(self) -> Vec<UiActionDescriptor> {
        UiActionId::ALL
            .iter()
            .copied()
            .filter(|id| id.surface() == self)
            .map(UiActionId::descriptor)
            .collect()
    }
}

impl fmt::Display for UiActionSurface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl FromStr for UiActionSurface {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "browser-toolbar" | "browser_toolbar" | "toolbar" => Ok(Self::BrowserToolbar),
            "status-bar" | "status_bar" | "status" => Ok(Self::StatusBar),
            "chat-message-bubble" | "chat_message_bubble" | "chat-bubble" | "chat" => {
                Ok(Self::ChatMessageBubble)
            }
            other => Err(eyre::eyre!(
                "Unknown UI surface {other:?}; expected browser-toolbar, status-bar, or chat-message-bubble"
            )),
        }
    }
}
