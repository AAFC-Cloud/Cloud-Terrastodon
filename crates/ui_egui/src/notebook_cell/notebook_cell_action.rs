use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use eframe::egui::Id;
use eframe::egui::Modifiers;

/// A structural notebook action requested by the cell widget.
pub(crate) enum NotebookCellAction {
    Select(Modifiers, Id),
    Advance,
    Remove,
    DisclosureChanged(NotebookCellDisclosure),
    SourceCommitted,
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
