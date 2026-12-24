use crate::ui_element_visibility::UiElementVisibility;

/// Declarative shell chrome action toggle rendered inside toolbar or status-bar context menus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellActionItem {
    pub key: &'static str,
    pub label: &'static str,
    pub default_visibility: UiElementVisibility,
}
