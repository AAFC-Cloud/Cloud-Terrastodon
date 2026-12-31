use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
mod action_subspace_view;
mod add_mod;
mod agent_chat;
pub mod app;
mod authorization_draft;
mod authorization_request_view;
mod authorization_review;
mod authorization_session;
mod authorization_snapshot;
pub mod autosave_info;
mod azure_account_action;
mod azure_account_confirmation;
mod azure_account_details;
mod azure_account_inventory_row;
mod azure_account_management;
mod azure_account_manager;
mod azure_account_manager_page;
mod azure_account_operation;
mod azure_account_operation_event;
mod azure_account_operation_origin;
pub mod azure_account_picker;
mod azure_account_picker_action;
mod azure_account_profile;
mod azure_account_profiles;
mod azure_account_registration;
mod azure_account_registration_form;
mod azure_account_sign_in_method;
mod azure_devops_organization_picker;
mod azure_devops_organization_tracking_form;
mod azure_devops_organization_user_row;
mod azure_devops_organization_users_ui;
mod azure_devops_pipeline_data;
mod azure_devops_pipeline_inventory;
mod azure_devops_pipeline_log_view;
mod azure_devops_pipeline_row;
mod azure_devops_pipeline_run_inventory;
mod azure_devops_pipeline_run_row;
mod azure_devops_pipeline_security_row;
mod azure_devops_pipeline_timeline;
mod azure_devops_pipeline_variable_row;
mod azure_devops_pipeline_variables_ui;
mod azure_devops_project_data;
mod azure_devops_project_data_ui;
mod azure_devops_project_inventory;
mod azure_devops_user_inventory;
mod azure_devops_user_license_draft;
mod azure_devops_work_item_description_ui;
mod azure_devops_work_item_draft;
mod azure_devops_work_item_editor;
mod azure_devops_work_item_form_ui;
mod azure_devops_work_item_inventory;
mod azure_devops_work_item_row;
mod azure_devops_work_item_scope;
mod azure_devops_work_item_table_ui;
mod azure_devops_work_item_tree;
mod azure_devops_work_item_view;
mod azure_tag_inventory;
mod azure_tag_inventory_entry;
mod azure_tag_inventory_row;
mod azure_tags_inventory_ui;
mod azure_tenant_management_action;
mod azure_tenant_management_target;
mod azure_tenant_management_update;
mod azure_tenant_manager;
mod azure_tracked_tenant_catalogue;
mod azure_tracked_tenant_row;
mod background_load;
mod background_window_size;
pub use background_window_size::BackgroundWindowSize;
pub mod canvas;
#[cfg(windows)]
pub(crate) use cloud_terrastodon_ui_shell::bundled_window_icon;
mod capture_gui_failure;
pub mod chat_view;
mod cloud_reflected_table_semantics;
mod cloud_value_presentations;
pub(crate) use cloud_terrastodon_ui_shell::cross_window_tab_drag;
mod artifact_preview;
mod diagnostic_artifacts;
mod diagnostic_page;
mod diagnostic_view;
pub mod draw_app;
mod entra_application_authentication_ui;
mod entra_application_azure_role_assignments;
mod entra_application_credential_metadata;
mod entra_application_credential_row;
mod entra_application_credential_status;
mod entra_application_permission_row;
mod entra_application_registration_azure_roles_ui;
mod entra_application_registration_row;
mod entra_application_registration_section;
mod entra_application_registration_sections_ui;
mod entra_application_registrations_ui;
mod entra_devops_permissions;
mod entra_directory;
mod entra_directory_inventory;
mod entra_directory_ui;
mod entra_group_data;
mod entra_group_directory_object_row;
pub mod entra_group_section;
mod entra_group_sections_ui;
mod entra_principal_azure_role_assignments;
mod entra_role_assignment_row;
mod entra_user_application_assignment_row;
mod entra_user_application_data;
mod entra_user_application_sections_ui;
mod entra_user_directory_attributes_ui;
mod entra_user_groups;
mod entra_user_groups_ui;
mod entra_user_permissions;
pub mod entra_user_section;
pub mod entra_user_subject;
pub mod file_drag_and_drop;
mod format_timestamp;
mod format_token_count;
mod gui_work_cache;
mod helix_account_details;
pub mod icons;
mod searchable_text;
pub use cloud_terrastodon_ui_shell::inheritance;
pub(crate) use cloud_terrastodon_ui_shell::inventory_table;
mod journal_inventory;
mod load_state;
mod local_path_preview;
pub use cloud_terrastodon_ui_shell::locale;
mod management_group_hierarchy;
mod management_group_inventory_row;
mod management_group_overview;
mod management_group_tree;
mod management_group_tree_row;
mod mod_details;
mod mod_manager;
mod mod_navigation;
mod mod_progress;
mod network_security_group_rule_rows;
mod network_security_group_rules;
mod network_security_rule_row;
mod notebook_cell;
mod notebook_cell_permission_row;
mod notebook_cell_selection;
mod notebook_history_ui;
mod notebook_host;
mod notebook_permissions_cache;
mod notebook_permissions_filter;
mod notebook_permissions_row;
mod notebook_permissions_sort;
mod notebook_permissions_sort_column;
mod notebook_permissions_ui;
mod notebook_registry;
mod notebook_row;
mod notebook_run_all;
mod notebook_run_progress;
mod notebook_ui;
mod notebook_value_preview;
mod notebook_variable_details;
mod notebook_variable_row;
pub mod notebook_view;
mod notebook_workspace;
mod notebook_write_grants;
mod notebook_write_queue;
mod operation_page;
mod operation_review_card;
mod path_executable;
mod pim_activation;
mod pim_activation_assignment;
mod pim_assignment_status;
mod pim_entra_role_assignment;
mod pim_role_inventory;
mod pim_role_row;
mod portal_about;
mod portal_address;
mod portal_address_format;
mod portal_audit_output;
mod portal_auditing;
mod portal_azure_audit;
mod portal_azure_content;
mod portal_azure_devops_audit;
mod portal_azure_devops_organization;
pub mod portal_azure_devops_organization_view;
mod portal_azure_devops_pipeline;
mod portal_azure_devops_pipeline_run;
mod portal_azure_devops_pipeline_run_target;
mod portal_azure_devops_pipeline_view;
mod portal_azure_devops_project;
pub mod portal_azure_devops_project_view;
mod portal_azure_devops_work_item;
mod portal_azure_devops_work_items;
mod portal_background_work;
mod portal_breadcrumbs;
mod portal_browser_control;
mod portal_browser_toolbar;
mod portal_demo_mode;
mod portal_demo_workspace;
pub(crate) use cloud_terrastodon_ui_shell::portal_filter_chip;
mod portal_helix_content;
mod portal_helix_server_form;
mod portal_helix_server_row;
mod portal_helix_server_ui;
pub mod portal_helix_server_view;
mod portal_helix_servers_ui;
mod portal_helix_ticket_console;
mod portal_helix_ticket_row;
mod portal_helix_work;
mod portal_helix_work_key;
mod portal_helix_work_order_lookup;
mod portal_helix_work_order_row;
mod portal_helix_work_orders_ui;
mod portal_hierarchy;
mod portal_history;
mod portal_history_entry;
mod portal_history_ui;
pub mod portal_home;
mod portal_log_exclusion;
mod portal_log_toast;
mod portal_log_ui;
pub mod portal_navigation;
mod portal_navigation_drag;
pub(crate) use cloud_terrastodon_ui_shell::portal_navigation_preferences;
mod portal_omnibox;
pub mod portal_page;
pub(crate) use cloud_terrastodon_ui_shell::portal_pane_id;
mod portal_pim;
mod portal_refresh;
pub mod portal_resource_output_target;
pub mod portal_resource_scope;
pub mod portal_scope_view;
pub(crate) use cloud_terrastodon_ui_shell::portal_search;
mod portal_section_tabs;
pub(crate) use cloud_terrastodon_ui_shell::portal_split_side;
mod portal_storage_audit_findings;
mod portal_storage_audit_format;
mod portal_storage_audit_row;
mod portal_tab;
mod portal_tab_action;
pub(crate) use cloud_terrastodon_ui_shell::portal_tab_id;
mod portal_tab_menu;
mod portal_tab_open;
pub mod portal_tab_target;
mod portal_tabs;
mod portal_tabs_bar;
mod portal_theme_section;
mod portal_theme_ui;
mod portal_toasts;
pub use cloud_terrastodon_ui_shell::portal_typography;
pub(crate) use cloud_terrastodon_ui_shell::portal_window;
pub(crate) use cloud_terrastodon_ui_shell::portal_window_id;
mod portal_work_item_leave;
mod portal_workspace;
mod preview_resize_grip;
mod reflected_output_rows;
mod reflected_output_table;
mod reflected_shape_renderer;
mod reflected_table;
mod reflected_table_column;
pub(crate) use cloud_terrastodon_ui_shell::reflected_table_group;
pub(crate) use cloud_terrastodon_ui_shell::reflected_table_row_details;
pub(crate) use cloud_terrastodon_ui_shell::reflected_table_rows;
pub(crate) use cloud_terrastodon_ui_shell::reflected_table_sort;
mod reflected_tree_expansion;
mod reflected_value;
mod reflected_value_tree;
pub mod registry_view;
mod resource_azure_essentials;
mod resource_detail_header;
mod resource_essentials;
mod resource_essentials_format;
mod resource_group_browser;
mod resource_group_filters;
mod resource_inventory;
mod resource_inventory_grouping;
mod resource_inventory_row;
mod resource_output;
mod resource_output_ui;
mod resource_snapshot;
pub(crate) use cloud_terrastodon_ui_shell::response_tooltip;
mod review_response_draft_editor;
mod rule_history_row;
mod rule_history_view;
mod rule_match_row;
mod rule_profile_picker;
pub mod run_app;
mod run_log_view;
mod saved_grant_cell_renderer;
mod saved_grant_row;
mod scope_activity;
mod scope_activity_filters;
mod scope_activity_log;
mod scope_activity_period;
mod scope_activity_results;
mod scope_cost;
mod scope_deny_assignment_row;
mod scope_detail;
mod scope_iam;
mod scope_iam_ancestry;
mod scope_iam_browser;
mod scope_iam_comparison;
mod scope_iam_denies;
mod scope_iam_inventory;
mod scope_iam_principals;
mod scope_iam_section;
mod scope_iam_snapshot;
mod scope_iam_thumbnails;
mod scope_navigation;
mod scope_role_assignment_filters;
mod scope_role_assignment_grouping;
mod scope_role_assignment_principal_link;
mod scope_role_assignment_row;
mod scope_role_assignment_scope_filter;
mod scope_role_assignments_view;
mod scope_role_definition_row;
mod scope_tag_draft_row;
mod scope_tags_browser;
mod scope_tags_editor;
mod scope_tags_ui;
mod shell_command_catalogue;
mod shell_command_details;
mod shell_command_row;
mod shell_navigation;
pub(crate) use cloud_terrastodon_ui_shell::sidebar_expansion_toggle;
pub(crate) use cloud_terrastodon_ui_shell::sidebar_state;
#[cfg(windows)]
mod sta_apartment;
pub(crate) use cloud_terrastodon_ui_shell::status_bar_presentation;
mod storage_account_browser;
mod storage_account_inspection;
mod storage_account_show_command;
mod storage_explorer;
mod storage_explorer_container_row;
mod storage_explorer_ui;
mod storage_networking;
pub(crate) use cloud_terrastodon_ui_shell::stream_arrival;
mod subscription_inventory_section;
pub(crate) use cloud_terrastodon_ui_shell::table_row_background;
mod terminal_text_style;
pub mod ui_action_descriptor;
pub mod ui_action_id;
pub mod ui_action_surface;
pub mod ui_appearance_patch;
pub mod ui_appearance_preferences;
pub use cloud_terrastodon_ui_shell::ui_appearance_scope;
pub mod ui_chat_palette_override;
pub use cloud_terrastodon_ui_shell::ui_element_visibility;
pub use cloud_terrastodon_ui_shell::ui_rgb_color;
pub mod ui_strings;
pub(crate) use cloud_terrastodon_ui_shell::ui_theme_colors;
pub use cloud_terrastodon_ui_shell::ui_theme_mode;
pub mod widgets;
pub(crate) use cloud_terrastodon_ui_shell::win32_window;
mod window_capture;
mod window_control;
mod window_event_log;
pub(crate) use cloud_terrastodon_ui_shell::window_placement;
pub(crate) use cloud_terrastodon_ui_shell::window_placement_tracker;
pub mod windows;
#[cfg(windows)]
pub(crate) use cloud_terrastodon_ui_shell::windows_focus_sync;
pub mod workers;

use crate::format_timestamp::format_timestamp;
mod gui_launch;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_cache::WorkCacheActivity;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
pub use gui_launch::GuiLaunch;
pub use portal_address::format_shell_command;
pub use run_app::egui_main_with_options;
use std::future::Future;
use std::pin::Pin;
use teamy_tracing::capture::LogBuffer;

/// Run the desktop UI with the supplied local account catalogue. The window owns
/// a dedicated credential provider so an explicit reload can adopt new sessions.
/// Cache access uses the caller's executor owner.
#[inline(never)]
pub fn egui_main<'a>(
    app_info: String,
    azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
    authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
    account_store: CloudTerrastodonAccountStore,
    log_capture: LogBuffer,
    executor: &'a CloudTerrastodonExecutor,
) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + 'a>> {
    egui_main_with_options(
        app_info,
        azure_devops_organization,
        authentication,
        account_store,
        log_capture,
        executor,
        GuiLaunch::default(),
    )
}

/// Run the standalone desktop UI with cache ownership scoped to active jobs.
///
/// The supplied executor anchors cancellation and authentication. Its cache
/// must remain unacquired when it points at the same root as `activity`.
#[inline(never)]
pub fn egui_main_with_shared_cache<'a>(
    app_info: String,
    azure_devops_organization: Option<AzureDevOpsOrganizationUrl>,
    authentication: eyre::Result<Option<AzureBearerAuthenticationSelection>>,
    account_store: CloudTerrastodonAccountStore,
    log_capture: LogBuffer,
    executor: &'a CloudTerrastodonExecutor,
    activity: WorkCacheActivity,
) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + 'a>> {
    egui_main_with_options(
        app_info,
        azure_devops_organization,
        authentication,
        account_store,
        log_capture,
        executor,
        GuiLaunch {
            cache_activity: Some(activity),
            ..Default::default()
        },
    )
}

mod favorite_batch;
mod favorite_dialog;
mod favorite_editor;
mod favorite_folder_tree;
mod favorite_open_mode;
mod favorite_operation;
mod favorite_preview;
mod favorite_row_renderer;
mod favorite_transfer;
mod favorites_bar;
mod favorites_manager;
mod favorites_preferences;
#[cfg(test)]
mod favorites_tests;
mod group_selection_review;
mod nav_snapshot_worker;
mod navigation_disposition;
mod navigation_visit;
mod notebook_favorite_picker;
mod notebook_input_action;
mod notebook_return;
mod pending_navigation;
mod portal_drag_destination;
mod portal_favorites;
mod portal_navigation_address;
mod reviewed_favorites;
