use crate::app::MyApp;
use crate::entra_directory_ui::loaded;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use cloud_terrastodon_azure::EntraUserId;
use eframe::egui::CollapsingHeader;
use eframe::egui::Grid;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

pub(crate) fn show_entra_user_directory_attributes(app: &mut MyApp, ui: &mut Ui, id: EntraUserId) {
    if app.egui_config.demo_mode {
        ui.label("Directory attributes are hidden in Demo mode.");
        return;
    }
    app.load_entra_user_attributes(id, false);
    let Some(details) = app
        .azure
        .entra_directory
        .user_attributes
        .get(&id)
        .and_then(|response| loaded(ui, response, "Could not load directory attributes."))
    else {
        return;
    };
    ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Sign-in identities");
        if details.identities.is_empty() {
            ui.label("No sign-in identities returned.");
        } else {
            Grid::new(("user-identities", id))
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Sign-in type");
                    ui.strong("Issuer");
                    ui.strong("Issuer-assigned ID");
                    ui.end_row();
                    for identity in &details.identities {
                        ui.label(&identity.sign_in_type);
                        ui.label(&identity.issuer);
                        ui.add(Label::new(&identity.issuer_assigned_id).selectable(true));
                        ui.end_row();
                    }
                });
        }
        ui.add_space(8.0);
        CollapsingHeader::new("Graph properties")
            .default_open(true)
            .show(ui, |ui| ReflectedValue::new(details.as_ref()).show(ui));
    });
}
