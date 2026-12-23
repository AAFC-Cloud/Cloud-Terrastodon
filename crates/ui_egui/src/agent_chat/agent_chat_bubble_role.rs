use crate::ui_chat_palette_override::UiChatPaletteOverride;
use crate::ui_rgb_color::UiRgbColor;
use crate::ui_strings::UiStrings;

/// Semantic participant role for an Agent Chat transcript bubble.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AgentChatBubbleRole {
    User,
    Agent,
    Tool,
    System,
    Error,
}

impl AgentChatBubbleRole {
    pub(crate) const ALL: [Self; 5] = [
        Self::User,
        Self::Agent,
        Self::Tool,
        Self::System,
        Self::Error,
    ];

    #[must_use]
    pub(crate) fn from_label(label: &str) -> Self {
        match label {
            "You" => Self::User,
            "Tool" | "Tool command" => Self::Tool,
            "Stopped" | "System" => Self::System,
            "Error" => Self::Error,
            _ => Self::Agent,
        }
    }

    #[must_use]
    pub(crate) const fn label(self, strings: &UiStrings) -> &'static str {
        match self {
            Self::User => strings.user_bubble,
            Self::Agent => strings.agent_bubble,
            Self::Tool => strings.tool_bubble,
            Self::System => strings.system_bubble,
            Self::Error => strings.error_bubble,
        }
    }

    #[must_use]
    pub(crate) const fn override_color(
        self,
        palette: &UiChatPaletteOverride,
    ) -> Option<UiRgbColor> {
        match self {
            Self::User => palette.user,
            Self::Agent => palette.agent,
            Self::Tool => palette.tool,
            Self::System => palette.system,
            Self::Error => palette.error,
        }
    }

    pub(crate) fn set_override_color(
        self,
        palette: &mut UiChatPaletteOverride,
        color: Option<UiRgbColor>,
    ) {
        match self {
            Self::User => palette.user = color,
            Self::Agent => palette.agent = color,
            Self::Tool => palette.tool = color,
            Self::System => palette.system = color,
            Self::Error => palette.error = color,
        }
    }
}
