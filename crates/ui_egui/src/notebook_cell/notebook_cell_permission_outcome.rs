use eframe::egui::Color32;
use eframe::egui::Ui;

/// Authorization outcome recorded for one flattened stage in a Notebook cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotebookCellPermissionOutcome {
    Permit,
    Ask,
    Deny,
    Abstain,
    Pending,
}

impl NotebookCellPermissionOutcome {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Permit => "Permit",
            Self::Ask => "Ask",
            Self::Deny => "Deny",
            Self::Abstain => "Abstain",
            Self::Pending => "Pending",
        }
    }

    pub(crate) fn color(self, ui: &Ui) -> Color32 {
        match self {
            Self::Permit => Color32::from_rgb(16, 124, 16),
            Self::Ask => ui.visuals().warn_fg_color,
            Self::Deny => ui.visuals().error_fg_color,
            Self::Abstain | Self::Pending => ui.visuals().weak_text_color(),
        }
    }
}
