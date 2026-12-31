use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::scope_cost::cost_analysis_resource_row::CostAnalysisResourceRow;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Align;
use eframe::egui::Frame;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use egui_extras::Column;
use egui_extras::TableBuilder;

/// Expandable row details panel displaying a resource's nested meter breakdown
/// (`Service name | Service tier | Meter | Cost`) while also exposing the row to
/// the built-in `Rich` / `JSON` object inspector.
pub(crate) struct CostAnalysisResourceDetails;

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for CostAnalysisResourceDetails {
    fn height(&self, row: ReflectedValue<'row>) -> f32 {
        let count = row
            .get::<CostAnalysisResourceRow>()
            .map_or(1, |record| record.meters.len().max(1));
        (42.0 + (count as f32) * 24.0).clamp(84.0, 260.0)
    }

    fn inspectable_value(&self, row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        Some(row)
    }

    fn has_custom_summary(&self) -> bool {
        true
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let record = row.get::<CostAnalysisResourceRow>()?;
        if record.meters.is_empty() {
            ui.weak("No meter breakdown rows returned for this resource.");
            return None;
        }

        let border = UiThemeColors::subtle_border_color(ui.visuals());
        let fill = UiThemeColors::subtle_card_fill(ui.visuals());
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt(("cost-resource-meters", &record.row_key))
                    .max_height((height - 14.0).max(52.0))
                    .show(ui, |ui| {
                        TableBuilder::new(ui)
                            .id_salt(("cost-resource-meters-table", &record.row_key))
                            .striped(false)
                            .cell_layout(Layout::left_to_right(Align::Center))
                            .column(Column::initial(170.0).at_least(110.0).clip(true))
                            .column(Column::initial(140.0).at_least(90.0).clip(true))
                            .column(Column::remainder().at_least(140.0).clip(true))
                            .column(Column::exact(110.0))
                            .header(22.0, |mut header| {
                                header.col(|ui| {
                                    ui.label(RichText::new("Service name").small().strong());
                                });
                                header.col(|ui| {
                                    ui.label(RichText::new("Service tier").small().strong());
                                });
                                header.col(|ui| {
                                    ui.label(RichText::new("Meter").small().strong());
                                });
                                header.col(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new("Cost").small().strong());
                                    });
                                });
                            })
                            .body(|body| {
                                body.rows(22.0, record.meters.len(), |mut row| {
                                    let meter = &record.meters[row.index()];
                                    row.col(|ui| {
                                        ui.label(&meter.service_name);
                                    });
                                    row.col(|ui| {
                                        ui.label(&meter.service_tier);
                                    });
                                    row.col(|ui| {
                                        ui.label(&meter.meter);
                                    });
                                    row.col(|ui| {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(meter.cost.formatted())
                                                        .monospace(),
                                                );
                                            },
                                        );
                                    });
                                });
                            });
                    });
            });
        None
    }
}
