use crate::app::MyApp;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use eframe::egui::Id;
use eframe::egui::Ui;

/// Navigation and account actions available wherever the notebook presents a value.
pub(crate) enum NotebookOutputAction {
    OpenDirectory(PortalTabOpen),
    OpenMods(String),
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
    pub(crate) fn apply(self, app: &mut MyApp, ui: &mut Ui) {
        match self {
            Self::OpenDirectory(open) => {
                open.apply(app);
            }
            Self::OpenMods(owner) => {
                PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::Mods))
                    .open_with(app, move |app, _| app.mods.focus(owner));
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
