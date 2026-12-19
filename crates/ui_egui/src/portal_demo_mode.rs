use crate::app::MyApp;
use crate::azure_account_details::AzureAccountDetails;
use crate::azure_account_picker::AzureAccountPicker;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Ui;

pub(crate) fn show_demo_mode(app: &mut MyApp, ui: &mut Ui) {
    if let Some(result) = crate::background_load::receive(&mut app.demo_inventory) {
        let id = ui.make_persistent_id("demo-mode-error");
        let context = ui.ctx().clone();
        let tabs: Vec<_> = app.tabs.iter().map(|(_, tab, _)| tab.id).collect();
        app.confirm_work_item_leave(tabs, move |app| {
            match result.and_then(|(account, catalogue)| app.set_demo_account(account, catalogue)) {
                Ok(()) => {
                    context.data_mut(|d| d.remove::<String>(id));
                    context.request_discard("demo mode changed");
                }
                Err(error) => {
                    context.data_mut(|d| d.insert_temp(id, format!("{error:#}")));
                }
            }
        });
    }
    let busy = app.demo_inventory.is_some();
    ui.add_enabled_ui(!busy, |ui| show_account_controls(app, ui));
    if busy {
        ui.weak("Loading accounts…");
    }

    let error_id = ui.make_persistent_id("demo-mode-error");
    if let Some(error) = ui.data(|data| data.get_temp::<String>(error_id)) {
        ui.colored_label(ui.visuals().error_fg_color, error);
        if ui.button("Dismiss").clicked() {
            ui.data_mut(|data| data.remove::<String>(error_id));
        }
    }
}

fn show_account_controls(app: &mut MyApp, ui: &mut Ui) {
    if let Some(id) = app.egui_config.demo_account {
        ui.label("This window and Agent Chat use only the demo account and its tenant.");
        match app
            .account_picker
            .catalogue
            .as_ref()
            .map_err(|error| format!("{error:#}"))
            .and_then(|catalogue| catalogue.by_id(id).map_err(|error| format!("{error:#}")))
        {
            Ok(account) => {
                ui.strong(AzureAccountPicker::display_alias(
                    account.alias.as_str(),
                    true,
                ));
                ui.weak(AzureAccountDetails::namespace_label(&account.namespace));
            }
            Err(error) => show_catalogue_error(ui, error),
        }
        ui.add_space(8.0);
        if ui.button("Stop demo mode").clicked() {
            set_demo_account(app, ui, None);
        }
    } else {
        choose_demo_account(app, ui);
    }
}

fn show_catalogue_error(ui: &mut Ui, error: String) {
    let dismissed = ui.make_persistent_id("dismissed-account-error");
    if ui.data(|data| data.get_temp::<String>(dismissed)).as_ref() != Some(&error) {
        ui.colored_label(ui.visuals().error_fg_color, &error);
        if ui.button("Dismiss").clicked() {
            ui.data_mut(|data| data.insert_temp(dismissed, error));
        }
    }
}

fn choose_demo_account(app: &mut MyApp, ui: &mut Ui) {
    ui.label("Choose the only account this window and Agent Chat can use.");
    let selection_id = ui.make_persistent_id("demo-account-selection");
    let mut selected = ui.data(|data| data.get_temp::<CloudTerrastodonAccountId>(selection_id));
    match &app.account_picker.catalogue {
        Ok(catalogue) if !catalogue.accounts.is_empty() => {
            let account = selected.and_then(|id| catalogue.by_id(id).ok());
            selected = account.map(|account| account.id);
            let selected_text = account.map_or("Select an account", |account| {
                AzureAccountPicker::display_alias(account.alias.as_str(), app.egui_config.demo_mode)
            });
            let label = ui.label("Demo account");
            ComboBox::from_id_salt("demo-account-picker")
                .width(310.0)
                .selected_text(selected_text)
                .show_ui(ui, |ui| {
                    for account in &catalogue.accounts {
                        let alias = AzureAccountPicker::display_alias(
                            account.alias.as_str(),
                            app.egui_config.demo_mode,
                        );
                        let scope = AzureAccountDetails::namespace_label(&account.namespace);
                        ui.selectable_value(
                            &mut selected,
                            Some(account.id),
                            format!("{alias} · {scope}"),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
        }
        Ok(_) => {
            selected = None;
            ui.label("Register an account to start demo mode.");
        }
        Err(error) => {
            selected = None;
            show_catalogue_error(ui, format!("{error:#}"));
        }
    }
    if let Some(id) = selected {
        ui.data_mut(|data| data.insert_temp(selection_id, id));
    }
    ui.add_space(8.0);
    if ui
        .add_enabled(selected.is_some(), Button::new("Start demo mode"))
        .clicked()
        && let Some(id) = selected
    {
        set_demo_account(app, ui, Some(id));
    }
    if app.egui_config.demo_account.is_none()
        && app.egui_config.demo_mode
        && ui.button("Turn off redaction").clicked()
    {
        set_demo_account(app, ui, None);
    }
}

fn set_demo_account(app: &mut MyApp, ui: &Ui, account: Option<CloudTerrastodonAccountId>) {
    let store = app.account_store.clone();
    app.demo_inventory = Some(crate::background_load::launch(ui, move || {
        let catalogue = match account {
            Some(id) => store.load_for_account(id)?,
            None => store.load()?,
        };
        Ok((account, catalogue))
    }));
}
