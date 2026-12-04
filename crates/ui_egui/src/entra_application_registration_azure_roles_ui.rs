use crate::app::MyApp;
use crate::entra_application_azure_role_assignments::EntraApplicationAzureRoleAssignments;
use crate::entra_directory_ui::loaded;
use crate::portal_azure_content::PortalAzureContent;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationAzureRoleAssignmentListRequest;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use eframe::egui::Id;
use eframe::egui::Ui;

impl PortalAzureContent {
    pub(crate) fn can_refresh_entra_application_azure_roles(
        &self,
        application_object_id: EntraApplicationObjectId,
    ) -> bool {
        !matches!(
            self.entra_application_azure_roles
                .get(&application_object_id),
            Some(Loadable::Loading { .. })
        )
    }
}

impl MyApp {
    pub(crate) fn load_entra_application_azure_roles(
        &mut self,
        application_object_id: EntraApplicationObjectId,
        refresh: bool,
    ) {
        let Some(authentication) = self.ready_azure_authentication() else {
            return;
        };
        match self
            .azure
            .entra_application_azure_roles
            .get(&application_object_id)
        {
            Some(Loadable::Loading { .. }) => return,
            None | Some(Loadable::NotLoaded) => {}
            _ if !refresh => return,
            _ => {}
        }

        let _ = self.queue_entra_work(
            "Load Azure role assignments for this application",
            move |azure, load| {
                azure
                    .entra_application_azure_roles
                    .insert(application_object_id, load);
            },
            async move |executor| {
                EntraApplicationRegistrationAzureRoleAssignmentListRequest {
                    authentication,
                    application_object_id,
                    refresh,
                }
                .execute(&executor)
                .await
                .map(EntraApplicationAzureRoleAssignments::from)
            },
        );
    }
}

pub(crate) fn show_entra_application_azure_roles(
    app: &mut MyApp,
    ui: &mut Ui,
    application_object_id: EntraApplicationObjectId,
) {
    app.load_entra_application_azure_roles(application_object_id, false);
    let Some(result) = app
        .azure
        .entra_application_azure_roles
        .get(&application_object_id)
        .and_then(|result| {
            loaded(
                ui,
                result,
                "Could not load Azure role assignments for this application.",
            )
        })
    else {
        return;
    };

    if result.service_principal_id.is_none() {
        ui.label("This application has no service principal in the selected tenant.");
        return;
    }

    let id = Id::new((
        "entra-application-azure-roles",
        app.azure.account_generation,
        application_object_id,
    ));
    if let Some(open) = result.roles.show(ui, id, &mut app.azure.checkboxes) {
        open.apply(app);
    }
}
