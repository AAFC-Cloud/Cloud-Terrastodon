/// Independent horizontal (labels vs icons-only) and vertical (shown vs hidden)
/// layout state for a navigation or browser tab rail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SidebarState {
    /// Whether labels are shown beside icons while the rail is visible.
    pub expanded: bool,
    /// Whether the vertical strip is collapsed upward out of the side layout.
    pub collapsed_vertically: bool,
}

impl SidebarState {
    pub(crate) const fn expanded() -> Self {
        Self {
            expanded: true,
            collapsed_vertically: false,
        }
    }

    #[cfg(test)]
    pub(crate) const fn icons_only() -> Self {
        Self {
            expanded: false,
            collapsed_vertically: false,
        }
    }

    pub(crate) const fn collapsed_vertically(mut self) -> Self {
        self.collapsed_vertically = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_collapse_preserves_horizontal_expansion_choice() {
        let mut expanded = SidebarState::expanded();
        expanded.collapsed_vertically = true;
        assert!(expanded.expanded);
        assert!(expanded.collapsed_vertically);

        let icons_only = SidebarState::icons_only().collapsed_vertically();
        assert!(!icons_only.expanded);
        assert!(icons_only.collapsed_vertically);
    }
}
