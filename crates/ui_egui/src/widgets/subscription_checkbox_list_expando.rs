use super::subscription_checkbox_list::draw_subscription_checkbox_list;
use crate::app::MyApp;
use crate::icons::page_icon_clicked;
use crate::portal_page::PortalPage;
use crate::workers::load_subscriptions::load_subscriptions;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Id;
use eframe::egui::Ui;
use eframe::egui::Widget;
use eframe::egui::collapsing_header::CollapsingState;

pub fn draw_subscription_list_expando(app: &mut MyApp, ui: &mut Ui) {
    let mut expando = CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("subscriptions-expando"),
        false,
    );
    let toggle_key = expando.id();
    if app.azure.toggle_intents.remove(&toggle_key) {
        expando.toggle(ui);
    }
    if expando.is_open() && matches!(app.azure.subscriptions, Loadable::NotLoaded) {
        load_subscriptions(app);
    }
    expando
        .clone()
        .show_header(ui, |ui| draw_header(app, ui, toggle_key))
        .body(|ui| draw_subscription_checkbox_list(app, ui));
}

fn draw_header(app: &mut MyApp, ui: &mut Ui, toggle_key: Id) {
    match &app.azure.subscriptions {
        Loadable::Loaded { value: subs, .. } => {
            let subs = subs.clone();
            if page_icon_clicked(ui, PortalPage::Subscriptions) {
                app.azure.toggle_intents.insert(toggle_key);
            }

            let mut all = subs.iter().all(|sub| *app.checkbox_for(sub.id));
            let any = subs.iter().any(|sub| *app.checkbox_for(sub.id));
            let indeterminate = any && !all;
            let elem = ShellCheckbox::new(&mut all, "Subscriptions")
                .indeterminate(indeterminate)
                .ui(ui);
            if elem.changed() {
                for sub in subs.iter() {
                    *app.checkbox_for(sub.id) = all
                }
            }
        }
        _ => {
            if page_icon_clicked(ui, PortalPage::Subscriptions) {
                app.azure.toggle_intents.insert(toggle_key);
            }
            let elem = ui.label("Subscriptions");
            if elem.clicked() {
                app.azure.toggle_intents.insert(toggle_key);
            };
        }
    }
}
