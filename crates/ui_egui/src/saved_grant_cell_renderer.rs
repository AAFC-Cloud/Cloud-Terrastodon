use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use crate::saved_grant_row::SavedGrantRow;
use cloud_terrastodon_ui_shell::reflected_table_cell_renderer::ReflectedTableCellRenderer;
use eframe::egui::Color32;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::Ui;
use uuid::Uuid;

/// Renders interactive revocation buttons and match-status coloring in the `Saved grants` table.
pub(crate) struct SavedGrantCellRenderer {
    pub revoke: Option<Uuid>,
    pub revoking: bool,
}

impl<'row> ReflectedTableCellRenderer<'row, PortalTabOpen> for SavedGrantCellRenderer {
    fn show_cell(
        &mut self,
        ui: &mut Ui,
        column: &ReflectedTableColumn,
        row: ReflectedValue<'row>,
    ) -> Option<Option<PortalTabOpen>> {
        let grant = row.get::<SavedGrantRow>()?;
        match column.field.as_ref() {
            "action" => {
                if grant.active {
                    let clicked = ui
                        .add_enabled_ui(!self.revoking && self.revoke.is_none(), |ui| {
                            ui.small_button("Revoke")
                                .tooltip_above("Revoke this saved grant for future calls")
                                .clicked()
                        })
                        .inner;
                    if clicked {
                        self.revoke = Some(grant.permit_id);
                    }
                } else {
                    ui.weak("—");
                }
                Some(None)
            }
            "match_status" => {
                let color = if grant.match_status == "Matches" {
                    Color32::from_rgb(16, 124, 16)
                } else if grant.active {
                    ui.visuals().warn_fg_color
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.add(Label::new(RichText::new(grant.match_status).color(color)).truncate())
                    .tooltip_above(grant.match_status);
                Some(None)
            }
            _ => None,
        }
    }
}
