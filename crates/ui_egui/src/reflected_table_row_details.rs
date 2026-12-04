use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_value::ReflectedValue;
use eframe::egui::Ui;

/// Content displayed beneath an expanded reflected table row.
pub(crate) trait ReflectedTableRowDetails<'row> {
    fn height(&self, row: ReflectedValue<'row>) -> f32;

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen>;
}
