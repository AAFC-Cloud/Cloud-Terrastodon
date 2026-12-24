use crate::shell_strings::ShellStrings;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Visibility mode for an action rendered on a declarative UI chrome or content surface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum UiElementVisibility {
    /// Always rendered inline on the surface and also available in the context menu.
    #[default]
    Always,
    /// Rendered inline while the surface is hovered, and always available in the context menu.
    OnHover,
    /// Omitted from the inline surface, but available in the surface's context menu.
    MenuOnly,
    /// Hidden from both the inline surface and the surface's context menu.
    Hidden,
}

impl UiElementVisibility {
    pub const ALL: [Self; 4] = [Self::Always, Self::OnHover, Self::MenuOnly, Self::Hidden];

    /// Whether the control should be painted inline on the surface for the current hover state.
    #[must_use]
    pub const fn is_inline(self, hovered: bool) -> bool {
        match self {
            Self::Always => true,
            Self::OnHover => hovered,
            Self::MenuOnly | Self::Hidden => false,
        }
    }

    /// Whether the control should appear as an action inside the surface's context menu.
    #[must_use]
    pub const fn in_context_menu(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// Convert a legacy boolean chrome visibility flag to a surface visibility mode.
    #[must_use]
    pub const fn from_legacy_bool(visible: bool) -> Self {
        if visible { Self::Always } else { Self::Hidden }
    }

    /// Project back to a legacy boolean flag (true whenever rendered inline).
    #[must_use]
    pub const fn is_always_inline(self) -> bool {
        matches!(self, Self::Always)
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::OnHover => "on-hover",
            Self::MenuOnly => "menu-only",
            Self::Hidden => "hidden",
        }
    }

    #[must_use]
    pub fn label(self, strings: &(impl AsRef<ShellStrings> + ?Sized)) -> &'static str {
        let shell = strings.as_ref();
        match self {
            Self::Always => shell.visibility_always,
            Self::OnHover => shell.visibility_on_hover,
            Self::MenuOnly => shell.visibility_menu_only,
            Self::Hidden => shell.visibility_hidden,
        }
    }
}

impl fmt::Display for UiElementVisibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl FromStr for UiElementVisibility {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "always" => Ok(Self::Always),
            "on-hover" | "on_hover" | "hover" => Ok(Self::OnHover),
            "menu-only" | "menu_only" | "menu" => Ok(Self::MenuOnly),
            "hidden" | "hide" | "off" => Ok(Self::Hidden),
            other => Err(eyre::eyre!(
                "Unknown visibility {other:?}; expected always, on-hover, menu-only, or hidden"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_gates_inline_and_menu_consistently() {
        assert!(UiElementVisibility::Always.is_inline(false));
        assert!(UiElementVisibility::Always.is_inline(true));
        assert!(UiElementVisibility::Always.in_context_menu());

        assert!(!UiElementVisibility::OnHover.is_inline(false));
        assert!(UiElementVisibility::OnHover.is_inline(true));
        assert!(UiElementVisibility::OnHover.in_context_menu());

        assert!(!UiElementVisibility::MenuOnly.is_inline(true));
        assert!(UiElementVisibility::MenuOnly.in_context_menu());

        assert!(!UiElementVisibility::Hidden.is_inline(true));
        assert!(!UiElementVisibility::Hidden.in_context_menu());
    }

    #[test]
    fn parses_all_canonical_keys() -> eyre::Result<()> {
        for mode in UiElementVisibility::ALL {
            assert_eq!(mode.key().parse::<UiElementVisibility>()?, mode);
        }
        Ok(())
    }
}
