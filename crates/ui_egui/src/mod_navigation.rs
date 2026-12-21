use crate::app::MyApp;
use crate::portal_tab_target::PortalTabTarget;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Ui;

pub(crate) fn show_mod_section(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget) {
    let tab = app.tabs.active_id();
    let next = CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| {
            ui.push_id(tab, |ui| {
                if !matches!(target, PortalTabTarget::ModVersion(_)) {
                    ui.heading(target.title());
                    ui.add_space(8.0);
                }
                app.mods.show(ui, target)
            })
            .inner
        })
        .inner;
    if let Some(open) = next {
        open.apply(app);
    }
}
