use crate::app::MyApp;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_shell::NotebookId;
use eframe::egui::Id;
use eframe::egui::Ui;

/// Navigation and account actions available wherever the notebook presents a value.
pub(crate) enum NotebookOutputAction {
    Open(PortalTabOpen),
    OpenMods(PortalTabOpen, String),
    OpenAccount {
        authentication: AzureBearerAuthenticationSelection,
        reauthenticate: bool,
        background: bool,
    },
    StartAccountSignIn {
        status_id: Id,
        sign_in: AgentAccountSignIn,
    },
}

impl NotebookOutputAction {
    fn directory_link_error(
        account: &AzureBearerAuthenticationSelection,
        catalogue: Option<&CloudTerrastodonAccountCatalogue>,
        allowed: bool,
    ) -> Option<&'static str> {
        if !allowed {
            return Some(
                "This directory link is outside the active demo scope. Rerun the selection with an available demo account.",
            );
        }
        if !catalogue.is_some_and(|catalogue| catalogue.by_id(account.account_id).is_ok()) {
            return Some(
                "The account for this directory link is unavailable on this device. Sign in or rerun the selection with an available account.",
            );
        }
        None
    }

    pub(crate) fn apply(self, app: &mut MyApp, ui: &mut Ui, id: NotebookId) {
        if let Self::Open(open) | Self::OpenMods(open, _) = &self
            && let PortalTabOpen::DirectoryLink { account, .. } = open
        {
            let error = Self::directory_link_error(
                account,
                app.account_picker.catalogue.as_ref().ok(),
                app.demo_allows_account(account.account_id)
                    && app.demo_allows_tenant(account.tenant_id),
            );
            if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                workspace.navigation_error = error;
            }
            if error.is_some() {
                ui.ctx().request_repaint();
                return;
            }
        }
        match self {
            Self::Open(open) => {
                open.apply(app);
            }
            Self::OpenMods(open, owner) => {
                open.open_with(app, move |app, _| app.mods.focus(owner));
            }
            Self::OpenAccount {
                authentication,
                reauthenticate,
                background,
            } => {
                app.open_account_sign_in_page(authentication, reauthenticate, background);
            }
            Self::StartAccountSignIn { status_id, sign_in } => {
                match app.start_notebook_account_sign_in(sign_in, ui.ctx()) {
                    Ok(()) => ui.data_mut(|data| data.remove::<String>(status_id)),
                    Err(message) => {
                        ui.data_mut(|data| data.insert_temp(status_id, message.to_owned()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;

    #[test]
    fn notebook_persistence_explains_unavailable_directory_links() -> eyre::Result<()> {
        let account = AzureBearerAuthenticationSelection {
            account_id: "22222222-2222-4222-8222-222222222222".parse()?,
            tenant_id: "11111111-1111-4111-8111-111111111111".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        let empty = CloudTerrastodonAccountCatalogue::default();
        let check = NotebookOutputAction::directory_link_error;
        assert!(
            check(&account, Some(&empty), true)
                .unwrap()
                .contains("unavailable")
        );
        assert!(check(&account, None, true).unwrap().contains("Sign in"));
        assert!(
            check(&account, Some(&empty), false)
                .unwrap()
                .contains("demo scope")
        );
        Ok(())
    }
}
