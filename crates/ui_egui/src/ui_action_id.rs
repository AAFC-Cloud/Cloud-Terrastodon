use crate::ui_action_descriptor::UiActionDescriptor;
use crate::ui_action_surface::UiActionSurface;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_strings::UiStrings;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Typed identifier for every customizable UI chrome or message-bubble action.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Facet)]
#[repr(u8)]
pub enum UiActionId {
    // Browser toolbar
    ToolbarBack,
    ToolbarForward,
    ToolbarRefresh,
    ToolbarHome,
    ToolbarStudio,
    ToolbarAddress,
    ToolbarAddressFormat,
    ToolbarOpenInBrowser,
    ToolbarFavorite,
    ToolbarHistory,
    // Status bar
    StatusBarWork,
    StatusBarLogs,
    // Agent Chat message bubble
    ChatCopy,
    ChatCopyPaired,
    ChatPlainToggle,
    ChatModelTextToggle,
    ChatTokenBadge,
    ChatResend,
    ChatEditAndResend,
}

impl UiActionId {
    pub const ALL: [Self; 19] = [
        Self::ToolbarBack,
        Self::ToolbarForward,
        Self::ToolbarRefresh,
        Self::ToolbarHome,
        Self::ToolbarStudio,
        Self::ToolbarAddress,
        Self::ToolbarAddressFormat,
        Self::ToolbarOpenInBrowser,
        Self::ToolbarFavorite,
        Self::ToolbarHistory,
        Self::StatusBarWork,
        Self::StatusBarLogs,
        Self::ChatCopy,
        Self::ChatCopyPaired,
        Self::ChatPlainToggle,
        Self::ChatModelTextToggle,
        Self::ChatTokenBadge,
        Self::ChatResend,
        Self::ChatEditAndResend,
    ];

    #[must_use]
    pub const fn surface(self) -> UiActionSurface {
        match self {
            Self::ToolbarBack
            | Self::ToolbarForward
            | Self::ToolbarRefresh
            | Self::ToolbarHome
            | Self::ToolbarStudio
            | Self::ToolbarAddress
            | Self::ToolbarAddressFormat
            | Self::ToolbarOpenInBrowser
            | Self::ToolbarFavorite
            | Self::ToolbarHistory => UiActionSurface::BrowserToolbar,
            Self::StatusBarWork | Self::StatusBarLogs => UiActionSurface::StatusBar,
            Self::ChatCopy
            | Self::ChatCopyPaired
            | Self::ChatPlainToggle
            | Self::ChatModelTextToggle
            | Self::ChatTokenBadge
            | Self::ChatResend
            | Self::ChatEditAndResend => UiActionSurface::ChatMessageBubble,
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::ToolbarBack => "toolbar.back",
            Self::ToolbarForward => "toolbar.forward",
            Self::ToolbarRefresh => "toolbar.refresh",
            Self::ToolbarHome => "toolbar.home",
            Self::ToolbarStudio => "toolbar.studio",
            Self::ToolbarAddress => "toolbar.address",
            Self::ToolbarAddressFormat => "toolbar.address-format",
            Self::ToolbarOpenInBrowser => "toolbar.open-in-browser",
            Self::ToolbarFavorite => "toolbar.favorite",
            Self::ToolbarHistory => "toolbar.history",
            Self::StatusBarWork => "status-bar.work",
            Self::StatusBarLogs => "status-bar.logs",
            Self::ChatCopy => "chat.copy",
            Self::ChatCopyPaired => "chat.copy-paired",
            Self::ChatPlainToggle => "chat.plain-toggle",
            Self::ChatModelTextToggle => "chat.model-text-toggle",
            Self::ChatTokenBadge => "chat.token-badge",
            Self::ChatResend => "chat.resend",
            Self::ChatEditAndResend => "chat.edit-and-resend",
        }
    }

    #[must_use]
    pub const fn default_visibility(self) -> UiElementVisibility {
        match self {
            Self::ToolbarBack
            | Self::ToolbarForward
            | Self::ToolbarRefresh
            | Self::ToolbarStudio
            | Self::ToolbarAddress
            | Self::ToolbarAddressFormat
            | Self::ToolbarOpenInBrowser
            | Self::ToolbarFavorite
            | Self::ToolbarHistory
            | Self::StatusBarWork
            | Self::StatusBarLogs
            | Self::ChatCopyPaired
            | Self::ChatModelTextToggle
            | Self::ChatTokenBadge => UiElementVisibility::Always,
            Self::ToolbarHome => UiElementVisibility::Hidden,
            Self::ChatCopy | Self::ChatPlainToggle => UiElementVisibility::OnHover,
            Self::ChatResend | Self::ChatEditAndResend => UiElementVisibility::MenuOnly,
        }
    }

    #[must_use]
    pub const fn descriptor(self) -> UiActionDescriptor {
        UiActionDescriptor {
            id: self,
            surface: self.surface(),
            default_visibility: self.default_visibility(),
        }
    }

    #[must_use]
    pub const fn label(self, strings: &UiStrings) -> &'static str {
        match self {
            Self::ToolbarBack => strings.back,
            Self::ToolbarForward => strings.forward,
            Self::ToolbarRefresh => strings.refresh,
            Self::ToolbarHome => strings.home,
            Self::ToolbarStudio => strings.studio,
            Self::ToolbarAddress => strings.address_bar,
            Self::ToolbarAddressFormat => strings.address_format,
            Self::ToolbarOpenInBrowser => strings.open_in_browser,
            Self::ToolbarFavorite => strings.favorite,
            Self::ToolbarHistory => strings.history,
            Self::StatusBarWork => strings.background_work,
            Self::StatusBarLogs => strings.log_notices,
            Self::ChatCopy => strings.copy,
            Self::ChatCopyPaired => strings.copy_paired,
            Self::ChatPlainToggle => strings.plain_text,
            Self::ChatModelTextToggle => strings.sent_to_model,
            Self::ChatTokenBadge => strings.token_badge,
            Self::ChatResend => strings.resend,
            Self::ChatEditAndResend => strings.edit_and_resend,
        }
    }
}

impl fmt::Display for UiActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl FromStr for UiActionId {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let normalized = value.trim().to_ascii_lowercase().replace('_', "-");
        Self::ALL
            .iter()
            .copied()
            .find(|id| id.key() == normalized)
            .ok_or_else(|| {
                let valid = Self::ALL
                    .iter()
                    .map(|id| id.key())
                    .collect::<Vec<_>>()
                    .join(", ");
                eyre::eyre!("Unknown UI action {value:?}; expected one of: {valid}")
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_action_keys_are_unique_and_roundtrip() -> eyre::Result<()> {
        let mut seen = HashSet::new();
        for id in UiActionId::ALL {
            assert!(seen.insert(id.key()), "duplicate key {}", id.key());
            assert_eq!(id.key().parse::<UiActionId>()?, id);
        }
        Ok(())
    }
}
