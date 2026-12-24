use crate::shell_icon::ShellIcon;

/// One entry in the Main Navigation rail.
#[derive(Clone)]
pub struct ShellNavItem<R> {
    /// Stable persistence key used when reordering navigation items.
    pub key: &'static str,
    pub label: String,
    pub tooltip: Option<String>,
    pub icon: ShellIcon,
    pub route: R,
    pub active: bool,
    pub reorderable: bool,
}

impl<R> ShellNavItem<R> {
    #[must_use]
    pub fn new(
        key: &'static str,
        label: impl Into<String>,
        icon: ShellIcon,
        route: R,
        active: bool,
    ) -> Self {
        Self {
            key,
            label: label.into(),
            tooltip: None,
            icon,
            route,
            active,
            reorderable: true,
        }
    }

    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    #[must_use]
    pub fn pinned_position(mut self) -> Self {
        self.reorderable = false;
        self
    }
}
