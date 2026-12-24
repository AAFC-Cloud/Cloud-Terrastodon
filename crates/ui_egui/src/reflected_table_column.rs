use crate::portal_tab_open::PortalTabOpen;

/// Cloud Terrastodon's reflected table column backed by `cloud_terrastodon_ui_shell`.
pub(crate) type ReflectedTableColumn =
    cloud_terrastodon_ui_shell::reflected_table_column::ReflectedTableColumn<PortalTabOpen>;
