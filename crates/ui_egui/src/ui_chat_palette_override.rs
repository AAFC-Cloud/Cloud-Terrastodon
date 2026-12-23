use crate::ui_rgb_color::UiRgbColor;
use facet::Facet;

/// Optional user-selected accent overrides for Agent Chat bubble roles.
///
/// Any `None` field continues to derive cohesively from the Windows accent and active theme.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
pub struct UiChatPaletteOverride {
    #[facet(default)]
    pub user: Option<UiRgbColor>,
    #[facet(default)]
    pub agent: Option<UiRgbColor>,
    #[facet(default)]
    pub tool: Option<UiRgbColor>,
    #[facet(default)]
    pub system: Option<UiRgbColor>,
    #[facet(default)]
    pub error: Option<UiRgbColor>,
}

impl UiChatPaletteOverride {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.user.is_none()
            && self.agent.is_none()
            && self.tool.is_none()
            && self.system.is_none()
            && self.error.is_none()
    }
}
