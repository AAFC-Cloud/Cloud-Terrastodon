use crate::app::MyApp;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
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
    pub(crate) fn apply(self, app: &mut MyApp, ui: &mut Ui) {
        match self {
            Self::Open(open) => {
                if let PortalTabOpen::DirectoryLink { account, .. } = &open
                    && (!app.demo_allows_account(account.account_id)
                        || !app.demo_allows_tenant(account.tenant_id)
                        || !app
                            .account_picker
                            .catalogue
                            .as_ref()
                            .is_ok_and(|catalogue| catalogue.by_id(account.account_id).is_ok()))
                {
                    tracing::warn!(
                        "The notebook's directory account is unavailable. Choose an available account and rerun the selection."
                    );
                    return;
                }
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
