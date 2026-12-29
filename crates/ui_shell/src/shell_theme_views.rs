use crate::inheritance::Inheritance;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_tabs::PortalTabs;
use crate::portal_typography;
use crate::portal_window_id::PortalWindowId;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::shell_appearance_preferences::ShellAppearancePreferences;
use crate::shell_checkbox::ShellCheckbox;
use crate::shell_icon::ShellIcon;
use crate::shell_navigation_tile::navigation_tile;
use crate::shell_resource_header::ShellResourceHeader;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_choice::ShellThemeChoice;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_theme_route::ShellThemeRoute;
use crate::shell_theme_row::ShellThemeRow;
use crate::shell_theme_row_details::ShellThemeRowDetails;
use crate::shell_theme_section::ShellThemeSection;
use crate::shell_theme_selection::ShellThemeSelection;
use crate::shell_theme_store::ShellThemeStore;
use crate::ui_rgb_color::UiRgbColor;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Context;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Slider;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextFormat;
use eframe::egui::TextStyle;
use eframe::egui::Theme;
use eframe::egui::Ui;
use eframe::egui::text::LayoutJob;
use std::collections::HashMap;

fn open_theme_row<R: ShellThemeRoute>(row: ReflectedValue<'_>) -> Option<ShellTabOpen<R>> {
    let entry = row.get::<ShellThemeRow>()?;
    let id = ShellThemeId::try_from(entry.id.clone()).ok()?;
    Some(ShellTabOpen::Current(R::theme_detail_route(
        id,
        ShellThemeSection::Overview,
    )))
}

fn theme_row_icon(_ui: &Ui, _row: ReflectedValue<'_>) -> Option<ShellIcon> {
    Some(ShellIcon::Glyph("◆"))
}

/// Build the shared [`ShellResourceHeader`] for a Theme resource detail route.
#[must_use]
pub fn theme_resource_header<R: ShellThemeRoute>(
    ctx: &Context,
    theme_id: &ShellThemeId,
) -> ShellResourceHeader<R> {
    let store = ShellThemeStore::cached(ctx);
    let (title, polarity, source) = store.get(theme_id).map_or_else(
        || (theme_id.as_str().to_owned(), "Unknown", "Missing"),
        |theme| {
            (
                theme.name.clone(),
                if theme.is_dark { "Dark" } else { "Light" },
                if theme.built_in { "Built-in" } else { "Custom" },
            )
        },
    );
    ShellResourceHeader::new(ShellIcon::Glyph("◆"), title, "Theme")
        .with_parent("Themes", R::themes_inventory_route())
        .with_metadata([polarity.to_owned(), source.to_owned()])
}

/// Render the standard Resource Nav rail (`Overview`, `Palette`, `Syntax`, `Typography & shape`,
/// `JSON`) for a Theme resource route.
pub fn show_theme_resource_nav<R, M>(
    ui: &mut Ui,
    tabs: &mut PortalTabs<R, M>,
    pane: PortalPaneId,
    theme_id: &ShellThemeId,
    section: ShellThemeSection,
) -> Option<ShellTabOpen<R>>
where
    R: ShellThemeRoute,
    M: PortalTabMetadata<R>,
{
    let mut sidebar = tabs.pane_resource_navigation(pane);
    let canvas_fill = ShellThemeResource::active(ui).palette.canvas_color();
    let open = sidebar.show_resource(
        ui,
        "theme navigation",
        172.0,
        Frame::new().fill(canvas_fill),
        |ui, show_labels| {
            let mut destination = None;
            for candidate in ShellThemeSection::ALL {
                let icon = match candidate {
                    ShellThemeSection::Overview => ShellIcon::Glyph("◉"),
                    ShellThemeSection::Palette => ShellIcon::Glyph("◆"),
                    ShellThemeSection::Syntax => ShellIcon::Glyph("</"),
                    ShellThemeSection::Typography => ShellIcon::Glyph("Aa"),
                    ShellThemeSection::Json => ShellIcon::Glyph("{}"),
                };
                if let Some(open) = navigation_tile(
                    ui,
                    candidate.label(),
                    icon,
                    section == candidate,
                    show_labels,
                    || R::theme_detail_route(theme_id.clone(), candidate),
                ) {
                    destination = Some(open);
                }
            }
            destination
        },
    );
    tabs.set_pane_resource_navigation(pane, sidebar);
    open
}

/// Reusable `Themes` inventory view: shared global Auto/preset controls, per-app and
/// per-window overrides, custom theme creation, and a reflected table of all themes.
pub fn show_themes_inventory_view<R: ShellThemeRoute>(
    ui: &mut Ui,
    window_id: PortalWindowId,
) -> Option<ShellTabOpen<R>> {
    let mut open = None;
    let mut store = ShellThemeStore::cached(ui.ctx());
    let mut notice = ui
        .ctx()
        .data(|d| d.get_temp::<String>(Id::new("shell-theme-inventory-notice")));
    let system_dark = matches!(ui.ctx().system_theme(), Some(Theme::Dark));
    let appearance = ShellAppearancePreferences::load(ui.ctx());
    let active_theme = store.resolve_theme(&appearance, window_id, system_dark);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Themes");
                ui.add_space(12.0);
                if ui.button("+ New custom theme").clicked() {
                    let base = active_theme.clone();
                    let next_name = format!("{} Custom", base.name);
                    let id = store.unique_custom_id(&next_name);
                    let forked = base.fork(id.clone(), next_name);
                    match store.save_custom_theme(forked) {
                        Ok(_) => {
                            ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                            notice = None;
                            open = Some(ShellTabOpen::Current(R::theme_detail_route(
                                id,
                                ShellThemeSection::Palette,
                            )));
                        }
                        Err(error) => {
                            notice = Some(format!("Could not create custom theme: {error}"));
                        }
                    }
                }
                if ui.button("Refresh from disk").clicked() {
                    store = ShellThemeStore::reload(ui.ctx());
                    notice = Some("Reloaded shared themes from disk.".to_owned());
                }
            });
            ui.weak(format!(
                "Shared theme directory: {}  ·  Active in {}: {} ({})",
                store.directory.display(),
                window_id.label(),
                active_theme.name,
                if active_theme.is_dark {
                    "Dark"
                } else {
                    "Light"
                }
            ));

            if let Some(message) = notice.as_deref() {
                ui.add_space(6.0);
                let dismissed = ui
                    .horizontal_wrapped(|ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, message);
                        ui.small_button("Dismiss").clicked()
                    })
                    .inner;
                if dismissed {
                    notice = None;
                }
            }
            for warning in &store.load_warnings {
                ui.colored_label(ui.visuals().warn_fg_color, warning);
            }

            ui.add_space(10.0);
            show_theme_cascade_card(ui, window_id, &mut store, &mut notice);

            ui.add_space(14.0);
            let resources: Vec<ShellThemeResource> =
                store.all_themes().into_iter().cloned().collect();
            let rows: Vec<ShellThemeRow> = resources
                .iter()
                .map(|theme| {
                    ShellThemeRow::from_resource(
                        theme,
                        active_theme.id.as_str(),
                        &store.global_selection,
                    )
                })
                .collect();
            let columns = [
                ReflectedTableColumn::new("Theme", "name")
                    .with_width(210.0)
                    .with_identifier("id")
                    .with_shell_icon(theme_row_icon)
                    .with_navigation(open_theme_row::<R>),
                ReflectedTableColumn::new("Polarity", "polarity")
                    .with_width(84.0)
                    .groupable(),
                ReflectedTableColumn::new("Source", "source")
                    .with_width(92.0)
                    .groupable(),
                ReflectedTableColumn::new("Status", "role").with_width(150.0),
                ReflectedTableColumn::new("Description", "description").with_width(340.0),
                ReflectedTableColumn::new("Slug", "id")
                    .with_width(150.0)
                    .hidden_by_default(),
            ];
            let mut details = ShellThemeRowDetails::new(&resources);
            let mut checked = HashMap::new();
            let table_open = ReflectedTable::new("shell-themes-inventory", &columns)
                .without_selection()
                .with_result_count()
                .with_search_hint("Search themes by name, polarity, source, or slug")
                .initially_sorted_by("name")
                .show_explorable_with_details(
                    ui,
                    &rows,
                    |row| Id::new(("shell-theme-row", &row.id)),
                    &mut checked,
                    |_| {},
                    &mut details,
                );
            if open.is_none() {
                open = table_open;
            }
            if let Some(source_id) = details.fork_request
                && let Some(source) = store.get(&source_id).cloned()
            {
                let next_name = format!("{} Copy", source.name);
                let id = store.unique_custom_id(&next_name);
                let forked = source.fork(id.clone(), next_name);
                match store.save_custom_theme(forked) {
                    Ok(_) => {
                        ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                        open = Some(ShellTabOpen::Current(R::theme_detail_route(
                            id,
                            ShellThemeSection::Palette,
                        )));
                    }
                    Err(error) => notice = Some(format!("Could not fork theme: {error}")),
                }
            }
            if let Some(apply_id) = details.apply_global {
                let mut next = store.global_selection.clone();
                next.choice = ShellThemeChoice::Preset(apply_id);
                if let Err(error) = store.save_global_selection(next) {
                    notice = Some(format!("Could not update global theme: {error}"));
                } else {
                    ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                }
            }
        });

    ui.ctx().data_mut(|d| {
        let id = Id::new("shell-theme-inventory-notice");
        if let Some(message) = notice {
            d.insert_temp(id, message);
        } else {
            d.remove::<String>(id);
        }
    });
    open
}

fn show_theme_cascade_card(
    ui: &mut Ui,
    window_id: PortalWindowId,
    store: &mut ShellThemeStore,
    notice: &mut Option<String>,
) {
    Frame::new()
        .fill(UiThemeColors::subtle_card_fill(ui.visuals()))
        .stroke(Stroke::new(
            1.0,
            UiThemeColors::subtle_border_color(ui.visuals()),
        ))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.strong("Active theme cascade (Shared Global → This App → This Window)");
            ui.add_space(6.0);
            let all_themes: Vec<(ShellThemeId, String, bool)> = store
                .all_themes()
                .into_iter()
                .map(|t| (t.id.clone(), t.name.clone(), t.is_dark))
                .collect();

            Grid::new("shell-theme-cascade-grid")
                .num_columns(2)
                .spacing([18.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Shared global (all Teamy apps)");
                    let mut global = store.global_selection.clone();
                    let mut global_changed = false;
                    ui.horizontal_wrapped(|ui| {
                        let is_auto = matches!(global.choice, ShellThemeChoice::Auto);
                        if ui.selectable_label(is_auto, "Auto (System)").clicked() && !is_auto {
                            global.choice = ShellThemeChoice::Auto;
                            global_changed = true;
                        }
                        let selected_label = match &global.choice {
                            ShellThemeChoice::Auto => "Pin a preset…".to_owned(),
                            ShellThemeChoice::Preset(id) => theme_name(&all_themes, id),
                        };
                        ComboBox::from_id_salt("global-theme-preset")
                            .selected_text(selected_label)
                            .show_ui(ui, |ui| {
                                for (id, name, _) in &all_themes {
                                    let chosen =
                                        global.choice == ShellThemeChoice::Preset(id.clone());
                                    if ui.selectable_label(chosen, name).clicked() {
                                        global.choice = ShellThemeChoice::Preset(id.clone());
                                        global_changed = true;
                                    }
                                }
                            });
                    });
                    ui.end_row();

                    ui.label("Auto preferred presets");
                    ui.horizontal_wrapped(|ui| {
                        ui.weak("Light:");
                        ComboBox::from_id_salt("global-auto-light")
                            .selected_text(theme_name(&all_themes, &global.preferred_light))
                            .show_ui(ui, |ui| {
                                for (id, name, is_dark) in &all_themes {
                                    let label = if *is_dark {
                                        format!("{name} (Dark)")
                                    } else {
                                        name.clone()
                                    };
                                    if ui
                                        .selectable_label(global.preferred_light == *id, label)
                                        .clicked()
                                    {
                                        global.preferred_light = id.clone();
                                        global_changed = true;
                                    }
                                }
                            });
                        ui.add_space(8.0);
                        ui.weak("Dark:");
                        ComboBox::from_id_salt("global-auto-dark")
                            .selected_text(theme_name(&all_themes, &global.preferred_dark))
                            .show_ui(ui, |ui| {
                                for (id, name, is_dark) in &all_themes {
                                    let label = if *is_dark {
                                        name.clone()
                                    } else {
                                        format!("{name} (Light)")
                                    };
                                    if ui
                                        .selectable_label(global.preferred_dark == *id, label)
                                        .clicked()
                                    {
                                        global.preferred_dark = id.clone();
                                        global_changed = true;
                                    }
                                }
                            });
                    });
                    ui.end_row();

                    if global_changed {
                        if let Err(error) = store.save_global_selection(global) {
                            *notice = Some(format!("Could not save shared selection: {error}"));
                        } else {
                            ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                        }
                    }

                    ui.label("This app");
                    ShellAppearancePreferences::edit(ui, |prefs, ui| {
                        let current = prefs.effective_app_theme_override();
                        let label = match &current {
                            Inheritance::Inherit => {
                                format!("Inherit ({})", store.global_selection.summary())
                            }
                            Inheritance::Override(sel) => format_selection_name(&all_themes, sel),
                        };
                        ComboBox::from_id_salt("app-theme-override")
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        matches!(current, Inheritance::Inherit),
                                        format!("Inherit ({})", store.global_selection.summary()),
                                    )
                                    .clicked()
                                {
                                    prefs.set_app_theme_selection(Inheritance::Inherit);
                                }
                                if ui
                                    .selectable_label(
                                        matches!(
                                            current,
                                            Inheritance::Override(ShellThemeSelection {
                                                choice: ShellThemeChoice::Auto,
                                                ..
                                            })
                                        ),
                                        "Auto (System)",
                                    )
                                    .clicked()
                                {
                                    prefs.set_app_theme_selection(Inheritance::Override(
                                        ShellThemeSelection {
                                            choice: ShellThemeChoice::Auto,
                                            preferred_light: store
                                                .global_selection
                                                .preferred_light
                                                .clone(),
                                            preferred_dark: store
                                                .global_selection
                                                .preferred_dark
                                                .clone(),
                                        },
                                    ));
                                }
                                ui.separator();
                                for (id, name, _) in &all_themes {
                                    let chosen = matches!(
                                        &current,
                                        Inheritance::Override(sel)
                                            if sel.choice == ShellThemeChoice::Preset(id.clone())
                                    );
                                    if ui.selectable_label(chosen, name).clicked() {
                                        prefs.set_app_theme_selection(Inheritance::Override(
                                            ShellThemeSelection::pinned(id.clone()),
                                        ));
                                    }
                                }
                            });
                    });
                    ui.end_row();

                    ui.label(format!("This window ({})", window_id.label()));
                    ShellAppearancePreferences::edit(ui, |prefs, ui| {
                        let current = prefs.effective_window_theme_override(window_id);
                        let parent_sel = match prefs.effective_app_theme_override() {
                            Inheritance::Inherit => store.global_selection.clone(),
                            Inheritance::Override(sel) => sel,
                        };
                        let parent_label = format_selection_name(&all_themes, &parent_sel);
                        let label = match &current {
                            Inheritance::Inherit => format!("Inherit ({parent_label})"),
                            Inheritance::Override(sel) => format_selection_name(&all_themes, sel),
                        };
                        ComboBox::from_id_salt(("window-theme-selection", window_id))
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        matches!(current, Inheritance::Inherit),
                                        format!("Inherit ({parent_label})"),
                                    )
                                    .clicked()
                                {
                                    prefs.set_window_theme_selection(
                                        window_id,
                                        Inheritance::Inherit,
                                    );
                                }
                                if ui
                                    .selectable_label(
                                        matches!(
                                            current,
                                            Inheritance::Override(ShellThemeSelection {
                                                choice: ShellThemeChoice::Auto,
                                                ..
                                            })
                                        ),
                                        "Auto (System)",
                                    )
                                    .clicked()
                                {
                                    prefs.set_window_theme_selection(
                                        window_id,
                                        Inheritance::Override(ShellThemeSelection {
                                            choice: ShellThemeChoice::Auto,
                                            preferred_light: parent_sel.preferred_light.clone(),
                                            preferred_dark: parent_sel.preferred_dark.clone(),
                                        }),
                                    );
                                }
                                ui.separator();
                                for (id, name, _) in &all_themes {
                                    let chosen = matches!(
                                        &current,
                                        Inheritance::Override(sel)
                                            if sel.choice == ShellThemeChoice::Preset(id.clone())
                                    );
                                    if ui.selectable_label(chosen, name).clicked() {
                                        prefs.set_window_theme_selection(
                                            window_id,
                                            Inheritance::Override(ShellThemeSelection::pinned(
                                                id.clone(),
                                            )),
                                        );
                                    }
                                }
                            });
                    });
                    ui.end_row();
                });
        });
}

fn theme_name(all: &[(ShellThemeId, String, bool)], id: &ShellThemeId) -> String {
    all.iter()
        .find(|(candidate, _, _)| candidate == id)
        .map_or_else(|| id.as_str().to_owned(), |(_, name, _)| name.clone())
}

fn format_selection_name(
    all: &[(ShellThemeId, String, bool)],
    selection: &ShellThemeSelection,
) -> String {
    match &selection.choice {
        ShellThemeChoice::Auto => format!(
            "Auto ({} / {})",
            theme_name(all, &selection.preferred_light),
            theme_name(all, &selection.preferred_dark)
        ),
        ShellThemeChoice::Preset(id) => theme_name(all, id),
    }
}

/// Reusable single-theme resource detail view supporting `Overview`, `Palette`, `Syntax`,
/// `Typography`, and `JSON` Resource Nav sections.
pub fn show_theme_resource_view<R: ShellThemeRoute>(
    ui: &mut Ui,
    window_id: PortalWindowId,
    theme_id: &ShellThemeId,
    section: ShellThemeSection,
) -> Option<ShellTabOpen<R>> {
    let mut store = ShellThemeStore::cached(ui.ctx());
    let Some(mut resource) = store.get(theme_id).cloned() else {
        ui.heading("Theme not found");
        ui.label(format!(
            "No built-in or custom theme with slug '{}' exists in {}.",
            theme_id,
            store.directory.display()
        ));
        if ui.button("Back to Themes").clicked() {
            return Some(ShellTabOpen::Current(R::themes_inventory_route()));
        }
        return None;
    };

    let mut open = None;
    let mut notice = ui
        .ctx()
        .data(|d| d.get_temp::<String>(Id::new(("shell-theme-detail-notice", theme_id.as_str()))));
    let mut dirty = false;

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Apply globally").clicked() {
                    let mut sel = store.global_selection.clone();
                    sel.choice = ShellThemeChoice::Preset(resource.id.clone());
                    if let Err(error) = store.save_global_selection(sel) {
                        notice = Some(format!("Could not apply globally: {error}"));
                    } else {
                        ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                        notice = Some(format!("Applied '{}' to all Teamy apps.", resource.name));
                    }
                }
                if ui.button("Apply to this app").clicked() {
                    ShellAppearancePreferences::mutate(ui.ctx(), |prefs| {
                        prefs.set_app_theme_selection(Inheritance::Override(
                            ShellThemeSelection::pinned(resource.id.clone()),
                        ));
                    });
                    notice = Some(format!("Applied '{}' to this app.", resource.name));
                }
                if ui.button("Apply to this window").clicked() {
                    ShellAppearancePreferences::mutate(ui.ctx(), |prefs| {
                        prefs.set_window_theme_selection(
                            window_id,
                            Inheritance::Override(ShellThemeSelection::pinned(resource.id.clone())),
                        );
                    });
                    notice = Some(format!(
                        "Applied '{}' to {}.",
                        resource.name,
                        window_id.label()
                    ));
                }
                if ui.button("Set as Auto light").clicked() {
                    let mut sel = store.global_selection.clone();
                    sel.preferred_light = resource.id.clone();
                    if let Err(error) = store.save_global_selection(sel) {
                        notice = Some(format!("Could not update Auto light: {error}"));
                    } else {
                        ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                        notice = Some(format!("Set '{}' as Auto light preset.", resource.name));
                    }
                }
                if ui.button("Set as Auto dark").clicked() {
                    let mut sel = store.global_selection.clone();
                    sel.preferred_dark = resource.id.clone();
                    if let Err(error) = store.save_global_selection(sel) {
                        notice = Some(format!("Could not update Auto dark: {error}"));
                    } else {
                        ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                        notice = Some(format!("Set '{}' as Auto dark preset.", resource.name));
                    }
                }
                ui.separator();
                let fork_label = if resource.built_in {
                    "Fork to edit"
                } else {
                    "Duplicate"
                };
                if ui.button(fork_label).clicked() {
                    let next_name = format!("{} Custom", resource.name);
                    let id = store.unique_custom_id(&next_name);
                    let forked = resource.fork(id.clone(), next_name);
                    match store.save_custom_theme(forked) {
                        Ok(_) => {
                            ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                            open = Some(ShellTabOpen::Current(R::theme_detail_route(id, section)));
                        }
                        Err(error) => notice = Some(format!("Could not fork theme: {error}")),
                    }
                }
                if !resource.built_in && ui.button("Delete").clicked() {
                    match store.delete_custom_theme(&resource.id) {
                        Ok(()) => {
                            ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                            open = Some(ShellTabOpen::Current(R::themes_inventory_route()));
                        }
                        Err(error) => notice = Some(format!("Could not delete theme: {error}")),
                    }
                }
            });

            if let Some(message) = notice.as_deref() {
                ui.add_space(6.0);
                let dismissed = ui
                    .horizontal_wrapped(|ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, message);
                        ui.small_button("Dismiss").clicked()
                    })
                    .inner;
                if dismissed {
                    notice = None;
                }
            }

            if resource.built_in
                && !matches!(section, ShellThemeSection::Overview | ShellThemeSection::Json)
            {
                ui.add_space(8.0);
                ui.weak("Built-in presets are read-only. Click 'Fork to edit' above to customize colors, syntax tokens, typography, or geometry.");
            }

            ui.add_space(10.0);
            let editable = !resource.built_in;
            match section {
                ShellThemeSection::Overview => {
                    show_theme_overview(ui, &mut resource, editable, &mut dirty);
                }
                ShellThemeSection::Palette => {
                    show_theme_palette_editor(ui, &mut resource, editable, &mut dirty);
                }
                ShellThemeSection::Syntax => {
                    show_theme_syntax_editor(ui, &mut resource, editable, &mut dirty);
                }
                ShellThemeSection::Typography => {
                    show_theme_typography_editor(ui, &mut resource, editable, &mut dirty);
                }
                ShellThemeSection::Json => {
                    show_theme_json_view(ui, &resource);
                }
            }
        });

    if dirty && !resource.built_in {
        if let Err(error) = store.save_custom_theme(resource) {
            notice = Some(format!("Could not save changes: {error}"));
        } else {
            ShellThemeStore::store_in_cache(ui.ctx(), store);
        }
    }

    ui.ctx().data_mut(|d| {
        let id = Id::new(("shell-theme-detail-notice", theme_id.as_str()));
        if let Some(message) = notice {
            d.insert_temp(id, message);
        } else {
            d.remove::<String>(id);
        }
    });
    open
}

fn show_theme_overview(
    ui: &mut Ui,
    theme: &mut ShellThemeResource,
    editable: bool,
    dirty: &mut bool,
) {
    Grid::new("theme-overview-metadata")
        .num_columns(2)
        .spacing([18.0, 8.0])
        .show(ui, |ui| {
            ui.label("Slug");
            ui.monospace(theme.id.as_str());
            ui.end_row();

            ui.label("Name");
            if editable {
                if ui
                    .add(TextEdit::singleline(&mut theme.name).desired_width(280.0))
                    .changed()
                {
                    *dirty = true;
                }
            } else {
                ui.strong(&theme.name);
            }
            ui.end_row();

            ui.label("Description");
            if editable {
                if ui
                    .add(TextEdit::singleline(&mut theme.description).desired_width(420.0))
                    .changed()
                {
                    *dirty = true;
                }
            } else {
                ui.label(&theme.description);
            }
            ui.end_row();

            ui.label("Polarity");
            if editable {
                ui.horizontal(|ui| {
                    if ui.selectable_label(!theme.is_dark, "Light").clicked() && theme.is_dark {
                        theme.is_dark = false;
                        *dirty = true;
                    }
                    if ui.selectable_label(theme.is_dark, "Dark").clicked() && !theme.is_dark {
                        theme.is_dark = true;
                        *dirty = true;
                    }
                });
            } else {
                ui.label(if theme.is_dark { "Dark" } else { "Light" });
            }
            ui.end_row();
        });

    ui.add_space(12.0);
    ui.strong("Live preview");
    ui.add_space(6.0);
    show_theme_live_preview(ui, theme);
}

fn show_theme_palette_editor(
    ui: &mut Ui,
    theme: &mut ShellThemeResource,
    editable: bool,
    dirty: &mut bool,
) {
    show_theme_live_preview(ui, theme);
    ui.add_space(12.0);
    let p = &mut theme.palette;
    let rows: [(&str, &mut UiRgbColor); 23] = [
        ("Canvas background", &mut p.canvas),
        ("Chrome bar (Omnibar / Tabs / Status)", &mut p.chrome_bar),
        ("Sidebar (Main nav / Resource nav)", &mut p.sidebar),
        ("Surface (controls / cards)", &mut p.surface),
        ("Hover fill", &mut p.hover),
        ("Selected fill", &mut p.selected),
        ("Input background", &mut p.input_bg),
        ("Subtle card fill", &mut p.subtle_card),
        ("Divider / hairline", &mut p.line),
        ("Control outline", &mut p.outline),
        ("Primary text", &mut p.text),
        ("Muted text", &mut p.muted),
        ("Accent", &mut p.accent),
        ("Accent ink", &mut p.accent_ink),
        ("Hyperlink", &mut p.link),
        ("Warning", &mut p.warning),
        ("Error", &mut p.error),
        ("Diff added text", &mut p.added),
        ("Diff added row fill", &mut p.added_fill),
        ("Diff added inline edit", &mut p.added_edit),
        ("Diff removed text", &mut p.removed),
        ("Diff removed row fill", &mut p.removed_fill),
        ("Diff removed inline edit", &mut p.removed_edit),
    ];
    color_grid(ui, "theme-palette-grid", rows, editable, dirty);
}

fn show_theme_syntax_editor(
    ui: &mut Ui,
    theme: &mut ShellThemeResource,
    editable: bool,
    dirty: &mut bool,
) {
    show_syntax_preview(ui, theme);
    ui.add_space(12.0);
    let p = &mut theme.palette;
    let rows: [(&str, &mut UiRgbColor); 11] = [
        ("Comment", &mut p.syntax_comment),
        ("Keyword", &mut p.syntax_keyword),
        ("Type", &mut p.syntax_type),
        ("Function", &mut p.syntax_function),
        ("Attribute", &mut p.syntax_attribute),
        ("String / literal", &mut p.syntax_literal),
        ("Number / constant", &mut p.syntax_number),
        ("Field / property", &mut p.syntax_field),
        ("Heading", &mut p.syntax_heading),
        ("Template delimiter", &mut p.syntax_template),
        ("Template argument", &mut p.syntax_template_argument),
    ];
    color_grid(ui, "theme-syntax-grid", rows, editable, dirty);
}

fn show_theme_typography_editor(
    ui: &mut Ui,
    theme: &mut ShellThemeResource,
    editable: bool,
    dirty: &mut bool,
) {
    show_theme_live_preview(ui, theme);
    ui.add_space(12.0);
    let definitions = ui.fonts_mut(|fonts| fonts.definitions().clone());
    ui.add_enabled_ui(editable, |ui| {
        Grid::new("theme-typography-grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                edit_optional_font_row(
                    ui,
                    "Proportional font",
                    "Bundled default (Allo Variable)",
                    &mut theme.typography.proportional_font,
                    &definitions,
                    dirty,
                );
                edit_optional_font_row(
                    ui,
                    "Heading font",
                    "Inherit proportional font",
                    &mut theme.typography.heading_font,
                    &definitions,
                    dirty,
                );
                edit_optional_font_row(
                    ui,
                    "Monospace font",
                    "Bundled default (Hack)",
                    &mut theme.typography.monospace_font,
                    &definitions,
                    dirty,
                );

                ui.label("Body text size");
                if ui
                    .add(Slider::new(&mut theme.typography.body_size, 11.0..=20.0).suffix(" pt"))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Small text size");
                if ui
                    .add(Slider::new(&mut theme.typography.small_size, 10.0..=18.0).suffix(" pt"))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Button text size");
                if ui
                    .add(Slider::new(&mut theme.typography.button_size, 11.0..=20.0).suffix(" pt"))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Heading size");
                if ui
                    .add(Slider::new(&mut theme.typography.heading_size, 16.0..=30.0).suffix(" pt"))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Monospace size");
                if ui
                    .add(
                        Slider::new(&mut theme.typography.monospace_size, 11.0..=22.0)
                            .suffix(" pt"),
                    )
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Omnibar rounded pill");
                if ui
                    .add(ShellCheckbox::new(
                        &mut theme.geometry.omnibar_pill,
                        "Use pill-shaped address bar",
                    ))
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Widget corner radius");
                if ui
                    .add(
                        Slider::new(&mut theme.geometry.widget_corner_radius, 0..=14).suffix(" px"),
                    )
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();

                ui.label("Window corner radius");
                if ui
                    .add(
                        Slider::new(&mut theme.geometry.window_corner_radius, 0..=18).suffix(" px"),
                    )
                    .changed()
                {
                    *dirty = true;
                }
                ui.end_row();
            });
    });
}

fn edit_optional_font_row(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    field: &mut Option<String>,
    definitions: &eframe::egui::FontDefinitions,
    dirty: &mut bool,
) {
    ui.label(label);
    let mut text = field.clone().unwrap_or_default();
    ui.horizontal(|ui| {
        if ui
            .add(
                TextEdit::singleline(&mut text)
                    .desired_width(220.0)
                    .hint_text(hint),
            )
            .changed()
        {
            let trimmed = text.trim();
            *field = (!trimmed.is_empty()).then(|| trimmed.to_owned());
            *dirty = true;
        }
        if let Some(configured) = field.as_deref() {
            if portal_typography::is_font_family_available(configured, definitions) {
                ui.weak("Resolved");
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, "Fallback to bundled");
            }
        }
    });
    ui.end_row();
}

fn show_theme_json_view(ui: &mut Ui, theme: &ShellThemeResource) {
    let encoded = facet_json::to_string_pretty(theme)
        .unwrap_or_else(|error| format!("Error encoding theme JSON: {error}"));
    ui.horizontal(|ui| {
        if ui.button("Copy JSON").clicked() {
            ui.ctx().copy_text(encoded.clone());
        }
    });
    ui.add_space(6.0);
    let mut read_only = encoded;
    ui.add(
        TextEdit::multiline(&mut read_only)
            .code_editor()
            .desired_width(f32::INFINITY)
            .desired_rows(24)
            .interactive(false),
    );
}

fn color_grid<const N: usize>(
    ui: &mut Ui,
    id: &str,
    rows: [(&str, &mut UiRgbColor); N],
    editable: bool,
    dirty: &mut bool,
) {
    Grid::new(id)
        .num_columns(3)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in rows {
                ui.label(label);
                let mut color = value.to_color32();
                ui.add_enabled_ui(editable, |ui| {
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        *value = UiRgbColor::from_color32(color);
                        *dirty = true;
                    }
                });
                ui.monospace(value.to_string());
                ui.end_row();
            }
        });
}

fn show_theme_live_preview(ui: &mut Ui, theme: &ShellThemeResource) {
    let p = theme.palette;
    let radius = theme.geometry.widget_corner_radius;
    Frame::new()
        .fill(p.canvas_color())
        .stroke(Stroke::new(1.0, p.line_color()))
        .corner_radius(theme.geometry.window_corner_radius)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            Frame::new()
                .fill(p.chrome_bar_color())
                .corner_radius(radius)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("←  →  ↻").color(p.muted_color()));
                        let pill_radius = if theme.geometry.omnibar_pill {
                            12
                        } else {
                            radius
                        };
                        Frame::new()
                            .fill(p.input_bg_color())
                            .stroke(Stroke::new(1.0, p.line_color()))
                            .corner_radius(pill_radius)
                            .inner_margin(Margin::symmetric(10, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("teamy-git theme show {}", theme.id))
                                        .monospace()
                                        .size(12.0)
                                        .color(p.text_color()),
                                );
                            });
                    });
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                Frame::new()
                    .fill(p.sidebar_color())
                    .corner_radius(radius)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        Frame::new()
                            .fill(p.selected_color())
                            .corner_radius(radius)
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(RichText::new("Overview").strong().color(p.text_color()));
                            });
                        ui.label(RichText::new("Files").color(p.muted_color()));
                    });
                ui.add_space(6.0);
                show_syntax_preview(ui, theme);
            });
        });
}

fn show_syntax_preview(ui: &mut Ui, theme: &ShellThemeResource) {
    let p = theme.palette;
    Frame::new()
        .fill(p.canvas_color())
        .stroke(Stroke::new(1.0, p.line_color()))
        .corner_radius(theme.geometry.widget_corner_radius)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let mono_family = ui
                .style()
                .text_styles
                .get(&TextStyle::Monospace)
                .map_or(eframe::egui::FontFamily::Monospace, |id| id.family.clone());
            let font = FontId::new(
                theme.typography.monospace_size.clamp(11.0, 18.0),
                mono_family,
            );
            let mut job = LayoutJob::default();
            let push = |job: &mut LayoutJob, text: &str, color: Color32, bg: Color32| {
                let mut fmt = TextFormat::simple(font.clone(), color);
                fmt.background = bg;
                job.append(text, 0.0, fmt);
            };
            push(
                &mut job,
                "# Terraform storage account\n",
                p.syntax_comment.to_color32(),
                Color32::TRANSPARENT,
            );
            push(
                &mut job,
                "resource ",
                p.syntax_keyword.to_color32(),
                Color32::TRANSPARENT,
            );
            push(
                &mut job,
                "\"azurerm_storage_account\" ",
                p.syntax_literal.to_color32(),
                Color32::TRANSPARENT,
            );
            push(
                &mut job,
                "\"main\" {\n",
                p.syntax_literal.to_color32(),
                Color32::TRANSPARENT,
            );
            push(&mut job, "+ ", p.added_color(), p.added_fill_color());
            push(
                &mut job,
                "  name",
                p.syntax_field.to_color32(),
                p.added_fill_color(),
            );
            push(&mut job, " = ", p.text_color(), p.added_fill_color());
            push(
                &mut job,
                "lower",
                p.syntax_function.to_color32(),
                p.added_fill_color(),
            );
            push(
                &mut job,
                "(var.name)  ",
                p.text_color(),
                p.added_fill_color(),
            );
            push(
                &mut job,
                "30\n",
                p.syntax_number.to_color32(),
                p.added_fill_color(),
            );
            push(
                &mut job,
                "−   deprecated = false\n",
                p.removed_color(),
                p.removed_fill_color(),
            );
            push(&mut job, "}", p.text_color(), Color32::TRANSPARENT);
            ui.label(job);
        });
}
