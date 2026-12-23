use crate::ui_action_id::UiActionId;
use crate::ui_action_surface::UiActionSurface;
use crate::ui_element_visibility::UiElementVisibility;

/// Declarative descriptor tying an action identifier to its owning surface and default visibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UiActionDescriptor {
    pub id: UiActionId,
    pub surface: UiActionSurface,
    pub default_visibility: UiElementVisibility,
}
