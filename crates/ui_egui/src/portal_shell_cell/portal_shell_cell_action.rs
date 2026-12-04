use crate::portal_tab_open::PortalTabOpen;

/// A structural notebook action requested by the cell widget.
pub(crate) enum PortalShellCellAction {
    Advance,
    Remove,
    OpenDirectory(PortalTabOpen),
}
