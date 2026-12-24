//! Reusable desktop browser-style `egui` shell foundation: Win32 physical-pixel
//! window placement, mixed-DPI minimum track-size guards, focus synchronization,
//! bundled typography, theme tokens, cascading `Inheritance<T>` preferences,
//! and shared chrome widgets.

#[cfg(windows)]
pub mod bundled_window_icon;
#[cfg(windows)]
mod dpi_change_guard;
pub mod inheritance;
pub mod locale;
pub mod monitor_work_area;
#[cfg(windows)]
mod placement_restore_guard;
pub mod portal_filter_chip;
pub mod portal_navigation_preferences;
pub mod portal_pane;
pub mod portal_pane_id;
pub mod portal_search;
pub mod portal_tab_group_id;
pub mod portal_tab_id;
pub mod portal_typography;
pub mod portal_window_id;
pub mod response_tooltip;
pub mod screen_rect;
pub mod shell_action_item;
pub mod shell_appearance_preferences;
pub mod shell_strings;
pub mod sidebar_expansion_toggle;
pub mod sidebar_presentation;
pub mod sidebar_state;
pub mod status_bar_presentation;
pub mod ui_appearance_scope;
pub mod ui_element_visibility;
pub mod ui_rgb_color;
pub mod ui_theme_colors;
pub mod ui_theme_mode;
pub mod win32_window;
pub mod window_dpi_guard;
pub mod window_placement;
mod window_placement_header;
pub mod window_placement_tracker;
mod window_placement_v1;
#[cfg(windows)]
mod window_subclass_state;
#[cfg(windows)]
pub mod windows_focus_sync;
