pub(crate) use crate::entra_devops_permissions::show_entra_user_devops_permissions;

use crate::app::MyApp;
use crate::entra_devops_permissions::EntraDevOpsPermissionOrganization;
use crate::entra_directory_ui::loaded;
use crate::entra_principal_azure_role_assignments::EntraPrincipalAzureRoleAssignments;
use cloud_terrastodon_azure::EntraUserAzureRoleAssignmentListRequest;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;

/// Permission discovery results for users, scoped to the tab's selected Entra account.
#[derive(Default)]
pub(crate) struct EntraUserPermissions {
    azure_roles: HashMap<EntraUserId, Loadable<EntraPrincipalAzureRoleAssignments>>,
    pub(crate) devops: HashMap<EntraUserId, Loadable<Vec<EntraDevOpsPermissionOrganization>>>,
}

impl EntraUserPermissions {
    pub(crate) fn is_loading(&self) -> bool {
        self.azure_roles.values().any(is_loading) || self.devops.values().any(is_loading)
    }

    pub(crate) fn can_refresh_azure_roles(&self, user_id: EntraUserId) -> bool {
        !self.azure_roles.get(&user_id).is_some_and(is_loading)
    }

    pub(crate) fn can_refresh_devops_permissions(&self, user_id: EntraUserId) -> bool {
        !self.devops.get(&user_id).is_some_and(is_loading)
    }
}

impl MyApp {
    pub(crate) fn load_entra_user_azure_roles(&mut self, user_id: EntraUserId, refresh: bool) {
        let Some(authentication) = self.ready_azure_authentication() else {
            return;
        };
        match self.azure.entra_user_permissions.azure_roles.get(&user_id) {
            Some(Loadable::Loading { .. }) => return,
            None | Some(Loadable::NotLoaded) => {}
            _ if !refresh => return,
            _ => {}
        }

        let _ = self.queue_entra_work(
            "Load Azure role assignments for this user",
            move |azure, load| {
                azure
                    .entra_user_permissions
                    .azure_roles
                    .insert(user_id, load);
            },
            async move |executor| {
                EntraUserAzureRoleAssignmentListRequest {
                    authentication,
                    user_id,
                }
                .execute(&executor)
                .with_invalidation(refresh)
                .await
                .map(EntraPrincipalAzureRoleAssignments::from)
            },
        );
    }
}

fn is_loading<T>(result: &Loadable<T>) -> bool {
    matches!(result, Loadable::Loading { .. })
}

pub(crate) fn show_entra_user_azure_roles(app: &mut MyApp, ui: &mut Ui, user_id: EntraUserId) {
    app.load_entra_user_azure_roles(user_id, false);
    let Some(result) = app
        .azure
        .entra_user_permissions
        .azure_roles
        .get(&user_id)
        .and_then(|result| {
            loaded(
                ui,
                result,
                "Could not load Azure role assignments for this user.",
            )
        })
    else {
        return;
    };
    let id = Id::new((
        "entra-user-azure-roles",
        app.azure.account_generation,
        user_id,
    ));
    if let Some(open) = result.show(ui, id, &mut app.azure.checkboxes) {
        open.apply(app);
    }
}
