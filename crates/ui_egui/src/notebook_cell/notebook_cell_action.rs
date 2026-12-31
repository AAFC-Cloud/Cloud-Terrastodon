use super::NotebookOutputAction;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use eframe::egui::Id;
use eframe::egui::Modifiers;

/// A structural notebook action requested by the cell widget.
pub(crate) enum NotebookCellAction {
    Select(Modifiers, Id),
    BeginDrag(Id),
    SaveResults(bool),
    ClearSaved,
    RunAbove,
    RunFromHere,
    Advance,
    Remove,
    DisclosureChanged(NotebookCellDisclosure),
    SourceCommitted,
    Output(NotebookOutputAction),
}
