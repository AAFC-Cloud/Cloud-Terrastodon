use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use eframe::egui::Id;

/// A structural notebook action requested by the cell widget.
pub(crate) enum PortalShellCellAction {
    Advance,
    Remove,
    OpenDirectory(PortalTabOpen),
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
