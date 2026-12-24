use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_shape_renderer::ReflectedShapeRenderer;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use cloud_terrastodon_ui_shell::reflected_table_semantics::ReflectedTableSemantics;
use eframe::egui::Id;
use eframe::egui::Ui;

/// Cloud Terrastodon domain formatting, sorting, shape links, and inspector
/// tree behavior for `cloud_terrastodon_ui_shell::reflected_table::ReflectedTable`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CloudReflectedTableSemantics;

impl ReflectedTableSemantics<PortalTabOpen> for CloudReflectedTableSemantics {
    fn table_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        value.cloud_table_text()
    }

    fn table_sort_key(&self, value: ReflectedValue<'_>) -> (Option<i128>, String) {
        value.cloud_table_sort_key()
    }

    fn default_navigation(&self, value: ReflectedValue<'_>) -> Option<PortalTabOpen> {
        value.navigation_target().map(PortalTabOpen::Current)
    }

    fn shape_label(&self, value: ReflectedValue<'_>) -> Option<String> {
        ReflectedShapeRenderer::for_value(value)?.label(value)
    }

    fn shape_expanded_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        ReflectedShapeRenderer::for_value(value)?.expanded_text(value)
    }

    fn show_shape_cell(
        &self,
        ui: &mut Ui,
        cell_id: Id,
        row: ReflectedValue<'_>,
        cell: ReflectedValue<'_>,
    ) -> Option<Option<PortalTabOpen>> {
        let renderer = ReflectedShapeRenderer::for_value(cell)?;
        Some(renderer.show(ui, cell_id, row, cell))
    }

    fn show_compound_inspector(&self, ui: &mut Ui, value: ReflectedValue<'_>) {
        value.show(ui);
    }
}
