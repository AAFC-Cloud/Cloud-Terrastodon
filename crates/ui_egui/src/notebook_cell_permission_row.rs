use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use eframe::egui::Color32;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::Ui;
use facet::Facet;
use std::collections::HashMap;

/// One flattened pipeline stage's permission evaluation formatted for the per-cell `ReflectedTable`.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub(crate) struct NotebookCellPermissionRow {
    pub stage_number: usize,
    pub stage: String,
    pub principal: &'static str,
    pub effects: String,
    pub outcome: &'static str,
    pub operation: String,
    pub reason: String,
}

impl NotebookCellPermissionRow {
    /// Render the searchable, groupable, expandable per-cell permissions table.
    pub(crate) fn show_table(ui: &mut Ui, rows: &[Self]) {
        let columns = [
            ReflectedTableColumn::new("Stage", "stage")
                .with_width(130.0)
                .with_cell_renderer(Self::render_stage),
            ReflectedTableColumn::new("Principal", "principal")
                .with_width(80.0)
                .groupable()
                .with_cell_renderer(Self::render_principal),
            ReflectedTableColumn::new("Effects", "effects")
                .with_width(96.0)
                .groupable()
                .with_cell_renderer(Self::render_effects),
            ReflectedTableColumn::new("Outcome", "outcome")
                .with_width(84.0)
                .groupable()
                .with_cell_renderer(Self::render_outcome),
            ReflectedTableColumn::new("Operation", "operation")
                .with_width(220.0)
                .with_cell_renderer(Self::render_operation),
            ReflectedTableColumn::new("Reason", "reason")
                .with_width(320.0)
                .with_cell_renderer(Self::render_reason),
        ];
        let _ = ReflectedTable::new("cell-permissions-table", &columns)
            .initially_unsorted()
            .without_selection()
            .with_result_count()
            .with_search_hint("Search stages, operations, outcomes")
            .with_object_inspector()
            .show_explorable(
                ui,
                rows,
                |row| Id::new((row.stage_number, &row.operation, row.principal)),
                &mut HashMap::new(),
            );
    }

    fn render_stage(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        if let Some((command, calls)) = text.rsplit_once(" ×") {
            ui.horizontal(|ui| {
                ui.add(Label::new(RichText::new(command).monospace()).truncate())
                    .tooltip_above(&text);
                ui.weak(format!("×{calls}"));
            });
        } else {
            ui.add(Label::new(RichText::new(&text).monospace()).truncate())
                .tooltip_above(&text);
        }
    }

    fn render_principal(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        let color = if text == "Agent" {
            Color32::from_rgb(107, 63, 160)
        } else {
            Color32::from_rgb(0, 95, 184)
        };
        ui.add(Label::new(RichText::new(&text).small().strong().color(color)).truncate())
            .tooltip_above(&text);
    }

    fn render_effects(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        let color = if text.contains("Write") {
            Color32::from_rgb(164, 38, 44)
        } else if text == "Pure" {
            ui.visuals().weak_text_color()
        } else {
            Color32::from_rgb(16, 124, 16)
        };
        ui.add(Label::new(RichText::new(&text).small().strong().color(color)).truncate())
            .tooltip_above(&text);
    }

    fn render_outcome(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        let color = match text.as_str() {
            "Permit" => Color32::from_rgb(16, 124, 16),
            "Ask" => ui.visuals().warn_fg_color,
            "Deny" => ui.visuals().error_fg_color,
            _ => ui.visuals().weak_text_color(),
        };
        ui.add(Label::new(RichText::new(&text).small().strong().color(color)).truncate())
            .tooltip_above(&text);
    }

    fn render_operation(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        ui.add(Label::new(RichText::new(&text).monospace().small()).truncate())
            .tooltip_above(&text);
    }

    fn render_reason(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let text = cell.table_text().unwrap_or_default();
        ui.add(Label::new(RichText::new(&text).small()).truncate())
            .tooltip_above(&text);
    }
}
