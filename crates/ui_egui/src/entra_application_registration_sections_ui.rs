use crate::app::MyApp;
use crate::entra_application_permission_row::EntraApplicationPermissionRow;
use crate::entra_directory_ui::loaded;
use crate::entra_group_directory_object_row::EntraGroupDirectoryObjectRow;
use crate::icons::portal_target_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::resource_detail_header::resource_detail_header;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationApiPermissionsRequest;
use cloud_terrastodon_azure::EntraApplicationRegistrationOwnerListRequest;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use eframe::egui::CollapsingHeader;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Margin;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use std::sync::Arc;

pub(crate) fn show_entra_application_api_permissions(
    app: &mut MyApp,
    ui: &mut Ui,
    application_object_id: EntraApplicationObjectId,
) {
    app.load_entra_application_api_permissions(application_object_id, false);
    let directory = &app.azure.entra_directory;
    let Some(permissions) = app
        .azure
        .entra_directory
        .app_registration_api_permissions
        .get(&application_object_id)
        .and_then(|response| {
            loaded(
                ui,
                response,
                "Could not load the application's API permissions.",
            )
        })
    else {
        return;
    };

    ui.heading("Configured permissions");
    let id = Id::new((
        "entra-application-api-permissions",
        app.azure.account_generation,
        application_object_id,
    ));
    let columns = [
        ReflectedTableColumn::new("API", "api_name")
            .with_width(290.0)
            .with_link("api_link")
            .with_identifier("resource_app_id")
            .groupable(),
        ReflectedTableColumn::new("Permission", "permission_name")
            .with_width(300.0)
            .with_identifier("permission_id")
            .with_secondary_text("permission_value"),
        ReflectedTableColumn::new("Type", "permission_type").groupable(),
    ];
    let mut rows = Vec::new();
    for api in permissions {
        let local_registration = directory
            .app_registration_details
            .values()
            .filter_map(Loadable::as_loaded)
            .map(Arc::as_ref)
            .chain(
                directory
                    .app_registrations
                    .rows(|registration| registration.id),
            )
            .find(|registration| registration.app_id == api.resource_app_id);
        let api_link = local_registration
            .map(|registration| PortalTabTarget::EntraAppRegistration(registration.id))
            .or_else(|| {
                api.resource_service_principal_id
                    .map(PortalTabTarget::EntraServicePrincipal)
            });
        let api_id = api.resource_app_id.to_string();
        let api_name = if app.egui_config.demo_mode {
            &api_id
        } else {
            local_registration
                .map(|registration| registration.display_name.as_str())
                .or(api.api_display_name.as_deref())
                .unwrap_or(&api_id)
        };
        if let Some(error) = &api.lookup_error {
            CollapsingHeader::new(format!("Could not resolve permissions for {api_name}"))
                .id_salt(api.resource_app_id)
                .show(ui, |ui| {
                    ui.label(error);
                });
        }
        rows.extend(api.resource_access.iter().map(|permission| {
            EntraApplicationPermissionRow::new(
                api.resource_app_id,
                api_name,
                api_link.clone(),
                permission,
            )
        }));
    }
    if let Some(open) = ReflectedTable::new(id, &columns)
        .initially_grouped_by("api_name")
        .with_search_hint("Search permissions")
        .with_result_count()
        .show_explorable(
            ui,
            &rows,
            |row| {
                id.with((
                    row.resource_app_id,
                    &row.permission_id,
                    &row.permission_type,
                ))
            },
            &mut app.azure.checkboxes,
        )
    {
        open.apply(app);
    }
}

pub(crate) fn show_entra_application_owners(
    app: &mut MyApp,
    ui: &mut Ui,
    application_object_id: EntraApplicationObjectId,
) {
    app.load_entra_application_owners(application_object_id, false);
    let Some(rows) = app
        .azure
        .entra_directory
        .app_registration_owners
        .get(&application_object_id)
        .and_then(|response| loaded(ui, response, "Could not load the application's owners."))
    else {
        return;
    };

    let id = Id::new((
        "entra-application-owners",
        app.azure.account_generation,
        application_object_id,
    ));
    let object_id = ReflectedTableColumn::new("Object ID", "object_id").with_width(300.0);
    let kind = ReflectedTableColumn::new("Type", "kind").groupable();
    let columns: &[ReflectedTableColumn] = if app.egui_config.demo_mode {
        &[
            object_id
                .with_link("principal_link")
                .with_icon(EntraGroupDirectoryObjectRow::icon),
            kind,
        ]
    } else {
        &[
            ReflectedTableColumn::new("Name", "name")
                .with_width(250.0)
                .with_link("principal_link")
                .with_icon(EntraGroupDirectoryObjectRow::icon),
            kind,
            object_id,
        ]
    };
    if let Some(open) = ReflectedTable::new(id, columns)
        .with_search_hint("Search owners")
        .with_result_count()
        .show_explorable(
            ui,
            rows,
            |row| id.with(&row.object_id),
            &mut app.azure.checkboxes,
        )
    {
        open.apply(app);
    }
}

pub(crate) fn show_entra_service_principal(
    app: &mut MyApp,
    ui: &mut Ui,
    id: EntraServicePrincipalObjectId,
) {
    let target = PortalTabTarget::EntraServicePrincipal(id);
    app.load_entra_directory(&target, false);
    let title = app.portal_tab_title(&target);
    let inventory = PortalTabTarget::Page(PortalPage::Entra);
    if resource_detail_header(
        ui,
        &title,
        "Enterprise application",
        "Microsoft Entra",
        portal_target_icon(app, &target),
        &inventory,
    )
    .is_some_and(|open| open.apply(app))
    {
        return;
    }
    Frame::NONE
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            if app.show_azure_authentication_required(ui) {
                return;
            }
            let Some(principal) = app
                .azure
                .entra_directory
                .service_principal_details
                .get(&id)
                .and_then(|response| {
                    loaded(ui, response, "Could not load the enterprise application.")
                })
            else {
                return;
            };
            ScrollArea::both().id_salt(id).show(ui, |ui| {
                Grid::new(("enterprise-app-overview", id))
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Application (client) ID");
                        ui.monospace(principal.app_id.to_string());
                        ui.end_row();
                        ui.label("Object ID");
                        ui.monospace(principal.id.to_string());
                        ui.end_row();
                        if !app.egui_config.demo_mode
                            && let Some(application_name) = &principal.app_display_name
                            && application_name != &principal.display_name
                        {
                            ui.label("App registration name");
                            ui.label(application_name);
                            ui.end_row();
                        }
                    });
                CollapsingHeader::new(format!("Application roles ({})", principal.app_roles.len()))
                    .id_salt((id, "app-roles"))
                    .show(ui, |ui| {
                        for role in &principal.app_roles {
                            CollapsingHeader::new(&role.display_name)
                                .id_salt(role.id)
                                .show(ui, |ui| ReflectedValue::new(role).show(ui));
                        }
                    });
                CollapsingHeader::new(format!(
                    "Delegated scopes ({})",
                    principal.oauth2_permission_scopes.len()
                ))
                .id_salt((id, "scopes"))
                .show(ui, |ui| {
                    for scope in &principal.oauth2_permission_scopes {
                        CollapsingHeader::new(
                            scope
                                .value
                                .as_deref()
                                .map_or_else(|| scope.id.to_string(), str::to_owned),
                        )
                        .id_salt(scope.id)
                        .show(ui, |ui| ReflectedValue::new(scope).show(ui));
                    }
                });
            });
        });
}

impl MyApp {
    pub(crate) fn load_entra_application_api_permissions(
        &mut self,
        application_object_id: EntraApplicationObjectId,
        refresh: bool,
    ) {
        let Some(authentication) = self.ready_azure_authentication() else {
            return;
        };
        let response = self
            .azure
            .entra_directory
            .app_registration_api_permissions
            .entry(application_object_id)
            .or_default();
        if crate::entra_directory::should_load(response, refresh) {
            let _ = self.queue_entra_work(
                "Load configured Entra API permissions",
                move |azure, load| {
                    azure
                        .entra_directory
                        .app_registration_api_permissions
                        .insert(application_object_id, load);
                },
                async move |executor| {
                    EntraApplicationRegistrationApiPermissionsRequest {
                        authentication,
                        application_object_id,
                        refresh,
                    }
                    .execute(&executor)
                    .await
                },
            );
        }
    }

    pub(crate) fn load_entra_application_owners(
        &mut self,
        application_object_id: EntraApplicationObjectId,
        refresh: bool,
    ) {
        let Some(authentication) = self.ready_azure_authentication() else {
            return;
        };
        self.load_entra_data_map(
            EntraApplicationRegistrationOwnerListRequest {
                authentication,
                application_object_id,
            },
            refresh,
            "Load Entra application owners",
            move |azure| {
                azure
                    .entra_directory
                    .app_registration_owners
                    .entry(application_object_id)
                    .or_default()
            },
            |owners| {
                owners
                    .iter()
                    .map(|owner| EntraGroupDirectoryObjectRow::new(owner))
                    .collect()
            },
        );
    }
}
