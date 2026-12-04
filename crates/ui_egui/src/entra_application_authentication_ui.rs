use crate::app::MyApp;
use crate::entra_directory_ui::loaded;
use crate::reflected_table_sort::ReflectedTableSort;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use eframe::egui::Grid;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

pub(crate) fn show_entra_application_authentication(
    app: &MyApp,
    ui: &mut Ui,
    application_object_id: EntraApplicationObjectId,
) {
    let Some(registration) = app
        .azure
        .entra_directory
        .app_registration_details
        .get(&application_object_id)
        .and_then(|state| {
            loaded(
                ui,
                state,
                "Could not load application authentication settings.",
            )
        })
    else {
        return;
    };
    ScrollArea::both()
        .id_salt(("application-authentication", application_object_id))
        .show(ui, |ui| {
            ui.heading("Redirect URIs");
            let platforms = [
                (
                    "Web",
                    registration
                        .web
                        .as_ref()
                        .map(|settings| settings.redirect_uris.as_slice())
                        .unwrap_or_default(),
                ),
                (
                    "Single-page application",
                    registration
                        .spa
                        .as_ref()
                        .map(|settings| settings.redirect_uris.as_slice())
                        .unwrap_or_default(),
                ),
                (
                    "Mobile and desktop",
                    registration
                        .public_client
                        .as_ref()
                        .map(|settings| settings.redirect_uris.as_slice())
                        .unwrap_or_default(),
                ),
            ];
            let mut redirects: Vec<_> = platforms
                .into_iter()
                .flat_map(|(platform, uris)| {
                    uris.iter().map(move |uri| {
                        (
                            platform,
                            (!app.egui_config.demo_mode).then(|| uri.to_string()),
                        )
                    })
                })
                .collect();
            if redirects.is_empty() {
                ui.label("No redirect URIs are configured.");
            } else {
                let table_id =
                    ui.make_persistent_id(("application-redirect-uris", application_object_id));
                let sort_id = table_id.with("sort");
                let mut sort = ui
                    .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
                    .unwrap_or(ReflectedTableSort::UNSORTED);
                match sort.column {
                    0 => redirects.sort_by_cached_key(|(platform, _)| sort.text_key(platform)),
                    1 => redirects.sort_by_cached_key(|(_, uri)| {
                        sort.text_key(uri.as_deref().unwrap_or("Hidden in demo mode"))
                    }),
                    _ => {}
                }
                if sort.descending {
                    redirects.reverse();
                }
                Grid::new(table_id)
                    .num_columns(3)
                    .spacing([16.0, 6.0])
                    .show(ui, |ui| {
                        sort.show_header(ui, "Platform", 0, sort_id);
                        sort.show_header(ui, "Redirect URI", 1, sort_id);
                        ui.end_row();
                        for (platform, uri) in redirects {
                            ui.label(platform);
                            if let Some(uri) = uri {
                                ui.monospace(&uri);
                                if ui.small_button("Copy").clicked() {
                                    ui.ctx().copy_text(uri);
                                }
                            } else {
                                ui.label("Hidden in demo mode");
                            }
                            ui.end_row();
                        }
                    });
            }

            let web = registration.web.as_ref();
            let implicit_grant = web.and_then(|web| web.implicit_grant_settings.as_ref());
            let settings = [
                (
                    "Supported account types",
                    registration.sign_in_audience.as_deref(),
                    false,
                ),
                (
                    "Default redirect URI",
                    registration.default_redirect_uri.as_deref(),
                    true,
                ),
                (
                    "Front-channel logout URL",
                    web.and_then(|web| web.logout_url.as_deref()),
                    true,
                ),
                (
                    "Allow public client flows",
                    registration.is_fallback_public_client.map(enabled),
                    false,
                ),
                (
                    "Implicit access tokens",
                    implicit_grant
                        .and_then(|settings| settings.enable_access_token_issuance)
                        .map(enabled),
                    false,
                ),
                (
                    "Implicit ID tokens",
                    implicit_grant
                        .and_then(|settings| settings.enable_id_token_issuance)
                        .map(enabled),
                    false,
                ),
            ];
            if settings
                .iter()
                .any(|(_, value, _)| value.is_some_and(|value| !value.is_empty()))
            {
                ui.add_space(16.0);
                ui.heading("Sign-in settings");
                Grid::new(("application-sign-in-settings", application_object_id))
                    .spacing([16.0, 6.0])
                    .show(ui, |ui| {
                        for (label, value, hide_in_demo) in settings {
                            let Some(value) = value.filter(|value| !value.is_empty()) else {
                                continue;
                            };
                            ui.label(label);
                            ui.label(if app.egui_config.demo_mode && hide_in_demo {
                                "Hidden in demo mode"
                            } else {
                                value
                            });
                            ui.end_row();
                        }
                    });
            }
        });
}

fn enabled(value: bool) -> &'static str {
    if value { "Enabled" } else { "Disabled" }
}
