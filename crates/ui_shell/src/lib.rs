//! Reusable desktop browser-style `egui` shell foundation: Win32 physical-pixel
//! window placement, mixed-DPI minimum track-size guards, focus synchronization,
//! bundled typography, theme tokens, cascading `Inheritance<T>` preferences,
//! generic tab/split/group/multi-window topology, and shared chrome widgets.

#[cfg(windows)]
pub mod bundled_window_icon;
pub mod cross_window_drop_target;
pub mod cross_window_tab_drag;
pub mod default_reflected_table_semantics;
#[cfg(windows)]
mod dpi_change_guard;
pub mod inheritance;
pub mod inventory_table;
pub mod locale;
pub mod monitor_work_area;
#[cfg(windows)]
mod placement_restore_guard;
pub mod portal_browser_control;
pub mod portal_filter_chip;
pub mod portal_navigation_preferences;
pub mod portal_pane;
pub mod portal_pane_id;
pub mod portal_pane_layout;
pub mod portal_route;
pub mod portal_search;
pub mod portal_shell;
pub mod portal_shell_host;
pub mod portal_split;
pub mod portal_split_handle;
pub mod portal_split_side;
pub mod portal_tab;
pub mod portal_tab_action;
pub mod portal_tab_drag;
pub mod portal_tab_group;
pub mod portal_tab_group_id;
pub mod portal_tab_group_ui;
pub mod portal_tab_id;
pub mod portal_tab_menu;
pub mod portal_tab_metadata;
pub mod portal_tabs;
pub mod portal_typography;
pub mod portal_window;
pub mod portal_window_id;
pub mod portal_window_pane_geometry;
pub mod reflected_object_format;
pub mod reflected_object_inspector;
pub mod reflected_table;
pub mod reflected_table_column;
pub mod reflected_table_column_preference;
pub mod reflected_table_columns_state;
pub mod reflected_table_group;
pub mod reflected_table_group_heading;
pub mod reflected_table_link;
pub mod reflected_table_object_details;
pub mod reflected_table_row_details;
pub mod reflected_table_rows;
pub mod reflected_table_semantics;
pub mod reflected_table_sort;
#[cfg(test)]
mod reflected_table_virtualization_tests;
pub mod reflected_value;
pub mod reflected_value_kind;
pub mod reflected_value_presentation;
pub mod reflected_value_presentation_descriptor;
pub mod response_tooltip;
pub mod screen_rect;
pub mod shell_action_item;
pub mod shell_appearance_preferences;
pub mod shell_breadcrumbs;
pub mod shell_icon;
pub mod shell_nav_item;
pub mod shell_navigation_drag;
pub mod shell_navigation_tile;
pub mod shell_omnibar_resolution;
pub mod shell_omnibar_state;
pub mod shell_resource_header;
pub mod shell_strings;
pub mod shell_tab_open;
pub mod shell_theme_choice;
pub mod shell_theme_geometry;
pub mod shell_theme_id;
pub mod shell_theme_palette;
pub mod shell_theme_resource;
pub mod shell_theme_route;
pub mod shell_theme_row;
pub mod shell_theme_row_details;
pub mod shell_theme_section;
pub mod shell_theme_selection;
pub mod shell_theme_store;
pub mod shell_theme_typography;
pub mod shell_theme_views;
pub mod shell_workspace;
pub mod sidebar_expansion_toggle;
pub mod sidebar_presentation;
pub mod sidebar_state;
pub mod status_bar_presentation;
pub mod stream_arrival;
pub mod table_filter;
pub mod table_row_background;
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
