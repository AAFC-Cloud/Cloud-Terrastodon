use crate::agent_chat::AgentChatBubblePalette;
use crate::agent_chat::AgentChatBubbleRole;
use crate::app::MyApp;
use crate::inheritance::Inheritance;
use crate::locale::Locale;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_page::PortalPage;
use crate::portal_section_tabs::portal_section_tabs;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_theme_section::PortalThemeSection;
use crate::portal_window_id::PortalWindowId;
use crate::ui_action_id::UiActionId;
use crate::ui_action_surface::UiActionSurface;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use crate::ui_appearance_scope::UiAppearanceScope;
use crate::ui_chat_palette_override::UiChatPaletteOverride;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_rgb_color::UiRgbColor;
use crate::ui_strings::UiStrings;
use crate::ui_theme_mode::UiThemeMode;
use cloud_terrastodon_ui_shell::shell_appearance_preferences::ShellAppearancePreferences;
use cloud_terrastodon_ui_shell::shell_theme_id::ShellThemeId;
use cloud_terrastodon_ui_shell::shell_theme_section::ShellThemeSection;
use cloud_terrastodon_ui_shell::shell_theme_views::show_theme_resource_nav;
use cloud_terrastodon_ui_shell::shell_theme_views::show_theme_resource_view;
use cloud_terrastodon_ui_shell::shell_theme_views::show_themes_inventory_view;
use cloud_terrastodon_ui_shell::shell_theme_views::theme_resource_header;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

pub(crate) fn show_portal_theme(app: &mut MyApp, ui: &mut Ui) {
    let window_id = app.tabs.active_window();
    let tab_id = app.tabs.active_id();
    if let Some(open) = show_portal_theme_view(ui, window_id, tab_id) {
        open.apply(app);
    }
}

pub(crate) fn show_portal_theme_resource(
    app: &mut MyApp,
    ui: &mut Ui,
    theme_id: &ShellThemeId,
    section: ShellThemeSection,
) {
    let window_id = app.tabs.active_window();
    let pane = app.tabs.active_pane();
    if let Some(open) =
        theme_resource_header::<PortalTabTarget>(ui.ctx(), theme_id).show(ui, |_| {})
        && PortalTabOpen::from_shell(open).apply(app)
    {
        return;
    }
    if let Some(open) = show_theme_resource_nav(ui, &mut app.tabs, pane, theme_id, section)
        && PortalTabOpen::from_shell(open).apply(app)
    {
        return;
    }
    if let Some(open) = CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| {
            show_theme_resource_view::<PortalTabTarget>(ui, window_id, theme_id, section)
        })
        .inner
    {
        PortalTabOpen::from_shell(open).apply(app);
    }
}

fn portal_theme_section_id() -> Id {
    Id::new("portal-theme-active-section-v1")
}

fn show_portal_theme_view(
    ui: &mut Ui,
    window_id: PortalWindowId,
    tab_id: PortalTabId,
) -> Option<PortalTabOpen> {
    let mut navigation = None;
    let current_prefs = UiAppearancePreferences::load(ui.ctx());
    let strings = current_prefs.strings(window_id, Some(tab_id));
    let section_id = ui.id().with(portal_theme_section_id());
    let mut active_section = ui
        .data(|d| d.get_temp::<PortalThemeSection>(section_id))
        .unwrap_or_default();

    ui.weak(strings.appearance_intro);
    ui.add_space(8.0);

    ui.horizontal_wrapped(|ui| {
        portal_section_tabs(
            ui,
            &mut active_section,
            PortalThemeSection::ALL,
            PortalThemeSection::label,
        );
        ui.add_space(12.0);
        let link = ui.button(strings.customize_chat_theme);
        if let Some(open) = PortalTabOpen::from_navigation_response(&link, || {
            PortalTabTarget::Page(PortalPage::ChatTheme)
        }) {
            navigation = Some(open);
        }
    });
    ui.data_mut(|d| d.insert_temp(section_id, active_section));
    ui.separator();
    ui.add_space(8.0);

    match active_section {
        PortalThemeSection::Themes => {
            if let Some(open) = show_themes_inventory_view::<PortalTabTarget>(ui, window_id) {
                navigation = Some(PortalTabOpen::from_shell(open));
            }
        }
        PortalThemeSection::Appearance => {
            show_portal_appearance_controls(ui, window_id, tab_id);
        }
    }

    navigation
}

fn show_portal_appearance_controls(ui: &mut Ui, window_id: PortalWindowId, tab_id: PortalTabId) {
    ScrollArea::vertical().show(ui, |ui| {
        let nav_snapshot = PortalNavigationPreferences::load(ui.ctx());
        let mut clear_app_theme_override = false;
        UiAppearancePreferences::edit(ui, |prefs, ui| {
            let strings = prefs.strings(window_id, Some(tab_id));
            ui.strong(strings.theme);
            ui.add_space(4.0);
            Grid::new("portal-theme-grid")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label(strings.scope_global);
                    ui.horizontal(|ui| {
                        for mode in UiThemeMode::ALL {
                            if ui
                                .selectable_value(&mut prefs.theme, mode, mode.label(strings))
                                .clicked()
                            {
                                clear_app_theme_override = true;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(format!("{} ({})", strings.scope_window, window_id.label()));
                    let mut window_theme = prefs
                        .window_themes
                        .get(&window_id.0)
                        .copied()
                        .unwrap_or(Inheritance::Inherit);
                    let selected_text = match window_theme {
                        Inheritance::Inherit => {
                            format!(
                                "{} ({})",
                                strings.inherit_parent,
                                prefs.theme.label(strings)
                            )
                        }
                        Inheritance::Override(mode) => mode.label(strings).to_owned(),
                    };
                    ComboBox::from_id_salt(("window-theme-override", window_id))
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut window_theme,
                                    Inheritance::Inherit,
                                    format!(
                                        "{} ({})",
                                        strings.inherit_parent,
                                        prefs.theme.label(strings)
                                    ),
                                )
                                .clicked()
                            {
                                prefs.set_window_theme(window_id, Inheritance::Inherit);
                            }
                            for mode in UiThemeMode::ALL {
                                if ui
                                    .selectable_value(
                                        &mut window_theme,
                                        Inheritance::Override(mode),
                                        mode.label(strings),
                                    )
                                    .clicked()
                                {
                                    prefs.set_window_theme(window_id, Inheritance::Override(mode));
                                }
                            }
                        });
                    ui.end_row();
                });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.strong(strings.language);
            ui.add_space(4.0);
            show_locale_pickers(ui, prefs, strings, window_id, tab_id);

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.strong(strings.chrome_surfaces);
            ui.add_space(6.0);
            show_surface_visibility_controls(
                ui,
                prefs,
                strings,
                window_id,
                tab_id,
                &nav_snapshot,
                &[
                    UiActionSurface::BrowserToolbar,
                    UiActionSurface::StatusBar,
                    UiActionSurface::ChatMessageBubble,
                ],
            );
        });
        if clear_app_theme_override {
            ShellAppearancePreferences::mutate(ui.ctx(), |shell| {
                shell.app_theme = Inheritance::Inherit;
            });
        }
        UiAppearancePreferences::load(ui.ctx()).sync_legacy_navigation(ui.ctx());
    });
}

pub(crate) fn show_portal_chat_theme(app: &mut MyApp, ui: &mut Ui) {
    let window_id = app.tabs.active_window();
    let tab_id = app.tabs.active_id();
    if let Some(open) = show_portal_chat_theme_view(ui, window_id, tab_id) {
        open.apply(app);
    }
}

fn show_portal_chat_theme_view(
    ui: &mut Ui,
    window_id: PortalWindowId,
    tab_id: PortalTabId,
) -> Option<PortalTabOpen> {
    let mut navigation = None;

    ScrollArea::vertical().show(ui, |ui| {
        let current_prefs = UiAppearancePreferences::load(ui.ctx());
        let strings = current_prefs.strings(window_id, Some(tab_id));
        ui.weak(strings.chat_theme_intro);
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            let link = ui.button(strings.change_theme);
            if let Some(open) = PortalTabOpen::from_navigation_response(&link, || {
                PortalTabTarget::Page(PortalPage::Theme)
            }) {
                navigation = Some(open);
            }
            if ui
                .add_enabled(
                    !current_prefs.chat_palette.is_empty(),
                    eframe::egui::Button::new(strings.reset_to_windows_accent),
                )
                .clicked()
            {
                UiAppearancePreferences::mutate(ui.ctx(), |prefs| {
                    prefs.chat_palette = UiChatPaletteOverride::default();
                });
            }
        });
        ui.add_space(12.0);

        let palette = AgentChatBubblePalette::for_ui(ui);
        let nav_snapshot = PortalNavigationPreferences::load(ui.ctx());
        UiAppearancePreferences::edit(ui, |prefs, ui| {
            let strings = prefs.strings(window_id, Some(tab_id));
            ui.strong(strings.custom_bubble_colors);
            ui.add_space(6.0);
            Grid::new("chat-bubble-palette-grid")
                .num_columns(4)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    for role in AgentChatBubbleRole::ALL {
                        ui.label(role.label(strings));
                        let active_color = role.override_color(&prefs.chat_palette).map_or_else(
                            || palette.accent_preview_color(role),
                            UiRgbColor::to_color32,
                        );
                        let mut edited = active_color;
                        if ui.color_edit_button_srgba(&mut edited).changed() {
                            role.set_override_color(
                                &mut prefs.chat_palette,
                                Some(UiRgbColor::from_color32(edited)),
                            );
                        }
                        let code = UiRgbColor::from_color32(edited).to_string();
                        ui.monospace(code);
                        if ui
                            .add_enabled(
                                role.override_color(&prefs.chat_palette).is_some(),
                                eframe::egui::Button::new(strings.reset),
                            )
                            .clicked()
                        {
                            role.set_override_color(&mut prefs.chat_palette, None);
                        }
                        ui.end_row();
                    }
                });

            ui.add_space(12.0);
            ui.strong(strings.live_preview);
            ui.add_space(6.0);
            let preview_palette =
                AgentChatBubblePalette::for_ui_with_override(ui, &prefs.chat_palette);
            for (role, sample) in [
                (
                    AgentChatBubbleRole::User,
                    "List resource groups in this tenant",
                ),
                (
                    AgentChatBubbleRole::Agent,
                    "Checking configured accounts and active subscriptions.",
                ),
                (
                    AgentChatBubbleRole::Tool,
                    "$ azure resource-group list | limit 5",
                ),
                (AgentChatBubbleRole::System, "Reply interrupted"),
                (
                    AgentChatBubbleRole::Error,
                    "Connection refused by local model runner",
                ),
            ] {
                let style = preview_palette.style_for_role(role);
                Frame::new()
                    .fill(style.fill)
                    .stroke(style.stroke)
                    .corner_radius(style.corner_radius)
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(role.label(strings))
                                .strong()
                                .color(style.label),
                        );
                        ui.label(sample);
                    });
                ui.add_space(4.0);
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.strong(strings.chat_bubble_actions);
            ui.add_space(6.0);
            show_surface_visibility_controls(
                ui,
                prefs,
                strings,
                window_id,
                tab_id,
                &nav_snapshot,
                &[UiActionSurface::ChatMessageBubble],
            );
        });
    });

    navigation
}

fn show_locale_pickers(
    ui: &mut Ui,
    prefs: &mut UiAppearancePreferences,
    strings: &UiStrings,
    window_id: PortalWindowId,
    tab_id: PortalTabId,
) {
    Grid::new("portal-locale-grid")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label(strings.scope_global);
            ui.horizontal(|ui| {
                for locale in Locale::ALL {
                    ui.selectable_value(&mut prefs.locale, locale, locale.native_name());
                }
            });
            ui.end_row();

            ui.label(format!("{} ({})", strings.scope_window, window_id.label()));
            let window_locale = prefs
                .window_locales
                .get(&window_id.0)
                .copied()
                .unwrap_or(Inheritance::Inherit);
            show_inherited_locale_combo(
                ui,
                ("window-locale-override", window_id),
                window_locale,
                prefs.locale,
                strings,
                |next| prefs.set_locale(UiAppearanceScope::Window(window_id), next),
            );
            ui.end_row();

            ui.label(strings.scope_tab);
            let tab_locale = prefs
                .tab_locales
                .get(&tab_id.0)
                .copied()
                .unwrap_or(Inheritance::Inherit);
            let parent_locale = prefs.effective_locale(window_id, None);
            show_inherited_locale_combo(
                ui,
                ("tab-locale-override", tab_id),
                tab_locale,
                parent_locale,
                strings,
                |next| prefs.set_locale(UiAppearanceScope::Tab(tab_id), next),
            );
            ui.end_row();
        });
}

fn show_inherited_locale_combo(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    mut current: Inheritance<Locale>,
    parent: Locale,
    strings: &UiStrings,
    mut on_change: impl FnMut(Inheritance<Locale>),
) {
    let selected_text = match current {
        Inheritance::Inherit => format!("{} ({})", strings.inherit_parent, parent.native_name()),
        Inheritance::Override(locale) => locale.native_name().to_owned(),
    };
    ComboBox::from_id_salt(id_salt)
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_value(
                    &mut current,
                    Inheritance::Inherit,
                    format!("{} ({})", strings.inherit_parent, parent.native_name()),
                )
                .clicked()
            {
                on_change(Inheritance::Inherit);
            }
            for locale in Locale::ALL {
                if ui
                    .selectable_value(
                        &mut current,
                        Inheritance::Override(locale),
                        locale.native_name(),
                    )
                    .clicked()
                {
                    on_change(Inheritance::Override(locale));
                }
            }
        });
}

fn show_surface_visibility_controls(
    ui: &mut Ui,
    prefs: &mut UiAppearancePreferences,
    strings: &UiStrings,
    window_id: PortalWindowId,
    tab_id: PortalTabId,
    nav_snapshot: &PortalNavigationPreferences,
    surfaces: &[UiActionSurface],
) {
    let scope_id = ui.make_persistent_id("ui-surface-edit-scope");
    let mut scope_choice = ui.data(|d| d.get_temp::<u8>(scope_id)).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.weak(strings.visibility);
        ui.selectable_value(&mut scope_choice, 0, strings.scope_global);
        ui.selectable_value(&mut scope_choice, 1, strings.scope_window);
        ui.selectable_value(&mut scope_choice, 2, strings.scope_tab);
    });
    ui.data_mut(|d| d.insert_temp(scope_id, scope_choice));
    let scope = match scope_choice {
        1 => UiAppearanceScope::Window(window_id),
        2 => UiAppearanceScope::Tab(tab_id),
        _ => UiAppearanceScope::Global,
    };
    ui.add_space(4.0);

    for &surface in surfaces {
        ui.strong(surface.label(strings));
        Grid::new(("surface-grid", surface.key(), scope_choice))
            .num_columns(3)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                for descriptor in surface.actions() {
                    let action = descriptor.id;
                    ui.label(action.label(strings));
                    ui.monospace(action.key());
                    show_visibility_combo(
                        ui,
                        prefs,
                        strings,
                        action,
                        scope,
                        window_id,
                        tab_id,
                        nav_snapshot,
                    );
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Explicitly passes preference state, scope identifiers, and legacy fallback without a parameter bag."
)]
fn show_visibility_combo(
    ui: &mut Ui,
    prefs: &mut UiAppearancePreferences,
    strings: &UiStrings,
    action: UiActionId,
    scope: UiAppearanceScope,
    window_id: PortalWindowId,
    tab_id: PortalTabId,
    nav_snapshot: &PortalNavigationPreferences,
) {
    match scope {
        UiAppearanceScope::Global => {
            let mut current =
                prefs.effective_visibility(action, PortalWindowId::ROOT, None, Some(nav_snapshot));
            ComboBox::from_id_salt(("vis-global", action.key()))
                .selected_text(current.label(strings))
                .show_ui(ui, |ui| {
                    for mode in UiElementVisibility::ALL {
                        if ui
                            .selectable_value(&mut current, mode, mode.label(strings))
                            .clicked()
                        {
                            prefs.set_visibility(
                                action,
                                UiAppearanceScope::Global,
                                Inheritance::Override(mode),
                            );
                        }
                    }
                });
        }
        UiAppearanceScope::Window(window) => {
            let parent =
                prefs.effective_visibility(action, PortalWindowId::ROOT, None, Some(nav_snapshot));
            let mut current = prefs
                .window_surface_visibility
                .get(&window.0)
                .and_then(|map| map.get(action.key()).copied())
                .unwrap_or(Inheritance::Inherit);
            let selected = match current {
                Inheritance::Inherit => {
                    format!("{} ({})", strings.inherit_parent, parent.label(strings))
                }
                Inheritance::Override(mode) => mode.label(strings).to_owned(),
            };
            ComboBox::from_id_salt(("vis-window", window, action.key()))
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut current,
                            Inheritance::Inherit,
                            format!("{} ({})", strings.inherit_parent, parent.label(strings)),
                        )
                        .clicked()
                    {
                        prefs.set_visibility(action, scope, Inheritance::Inherit);
                    }
                    for mode in UiElementVisibility::ALL {
                        if ui
                            .selectable_value(
                                &mut current,
                                Inheritance::Override(mode),
                                mode.label(strings),
                            )
                            .clicked()
                        {
                            prefs.set_visibility(action, scope, Inheritance::Override(mode));
                        }
                    }
                });
        }
        UiAppearanceScope::Tab(tab) => {
            let parent = prefs.effective_visibility(action, window_id, None, Some(nav_snapshot));
            let mut current = prefs
                .tab_surface_visibility
                .get(&tab.0)
                .and_then(|map| map.get(action.key()).copied())
                .unwrap_or(Inheritance::Inherit);
            let selected = match current {
                Inheritance::Inherit => {
                    format!("{} ({})", strings.inherit_parent, parent.label(strings))
                }
                Inheritance::Override(mode) => mode.label(strings).to_owned(),
            };
            ComboBox::from_id_salt(("vis-tab", tab, tab_id, action.key()))
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut current,
                            Inheritance::Inherit,
                            format!("{} ({})", strings.inherit_parent, parent.label(strings)),
                        )
                        .clicked()
                    {
                        prefs.set_visibility(action, scope, Inheritance::Inherit);
                    }
                    for mode in UiElementVisibility::ALL {
                        if ui
                            .selectable_value(
                                &mut current,
                                Inheritance::Override(mode),
                                mode.label(strings),
                            )
                            .clicked()
                        {
                            prefs.set_visibility(action, scope, Inheritance::Override(mode));
                        }
                    }
                });
        }
    }
}

/// Shared inline menu controls for switching theme/language or opening Theme/ChatTheme pages
/// from any chrome or bubble context menu.
pub(crate) fn show_appearance_menu_links(
    ui: &mut Ui,
    window_id: PortalWindowId,
    tab_id: Option<PortalTabId>,
    include_chat_theme: bool,
) -> Option<PortalTabOpen> {
    let prefs = UiAppearancePreferences::load(ui.ctx());
    let strings = prefs.strings(window_id, tab_id);
    let mut open = None;

    let theme_button =
        ui.add(eframe::egui::Button::new(strings.change_theme).frame_when_inactive(false));
    if let Some(destination) = PortalTabOpen::from_navigation_response(&theme_button, || {
        PortalTabTarget::Page(PortalPage::Theme)
    }) {
        ui.close();
        open = Some(destination);
    }
    if include_chat_theme {
        let chat_theme_button = ui.add(
            eframe::egui::Button::new(strings.customize_chat_theme).frame_when_inactive(false),
        );
        if let Some(destination) =
            PortalTabOpen::from_navigation_response(&chat_theme_button, || {
                PortalTabTarget::Page(PortalPage::ChatTheme)
            })
        {
            ui.close();
            open = Some(destination);
        }
    }

    ui.menu_button(strings.language, |ui| {
        UiAppearancePreferences::edit(ui, |prefs, ui| {
            let strings = prefs.strings(window_id, tab_id);
            ui.weak(strings.scope_global);
            for locale in Locale::ALL {
                if ui
                    .selectable_label(prefs.locale == locale, locale.native_name())
                    .clicked()
                {
                    prefs.locale = locale;
                    ui.close();
                }
            }
            ui.separator();
            ui.weak(strings.scope_window);
            let win_current = prefs
                .window_locales
                .get(&window_id.0)
                .copied()
                .unwrap_or(Inheritance::Inherit);
            if ui
                .selectable_label(
                    matches!(win_current, Inheritance::Inherit),
                    format!(
                        "{} ({})",
                        strings.inherit_parent,
                        prefs.locale.native_name()
                    ),
                )
                .clicked()
            {
                prefs.set_locale(UiAppearanceScope::Window(window_id), Inheritance::Inherit);
                ui.close();
            }
            for locale in Locale::ALL {
                if ui
                    .selectable_label(
                        win_current == Inheritance::Override(locale),
                        locale.native_name(),
                    )
                    .clicked()
                {
                    prefs.set_locale(
                        UiAppearanceScope::Window(window_id),
                        Inheritance::Override(locale),
                    );
                    ui.close();
                }
            }
            if let Some(tab) = tab_id {
                ui.separator();
                ui.weak(strings.scope_tab);
                let tab_current = prefs
                    .tab_locales
                    .get(&tab.0)
                    .copied()
                    .unwrap_or(Inheritance::Inherit);
                let parent = prefs.effective_locale(window_id, None);
                if ui
                    .selectable_label(
                        matches!(tab_current, Inheritance::Inherit),
                        format!("{} ({})", strings.inherit_parent, parent.native_name()),
                    )
                    .clicked()
                {
                    prefs.set_locale(UiAppearanceScope::Tab(tab), Inheritance::Inherit);
                    ui.close();
                }
                for locale in Locale::ALL {
                    if ui
                        .selectable_label(
                            tab_current == Inheritance::Override(locale),
                            locale.native_name(),
                        )
                        .clicked()
                    {
                        prefs
                            .set_locale(UiAppearanceScope::Tab(tab), Inheritance::Override(locale));
                        ui.close();
                    }
                }
            }
        });
    });

    open
}

/// Inline submenu to customize a single chat bubble role's color directly from a bubble right-click menu.
pub(crate) fn show_bubble_color_submenu(
    ui: &mut Ui,
    role: AgentChatBubbleRole,
    palette: &AgentChatBubblePalette,
    strings: &UiStrings,
) {
    ui.menu_button(strings.customize_bubble_color, |ui| {
        UiAppearancePreferences::edit(ui, |prefs, ui| {
            let strings = UiStrings::for_locale(strings.locale);
            ui.strong(role.label(strings));
            let active_color: Color32 = role.override_color(&prefs.chat_palette).map_or_else(
                || palette.accent_preview_color(role),
                UiRgbColor::to_color32,
            );
            let mut edited = active_color;
            ui.horizontal(|ui| {
                if ui.color_edit_button_srgba(&mut edited).changed() {
                    role.set_override_color(
                        &mut prefs.chat_palette,
                        Some(UiRgbColor::from_color32(edited)),
                    );
                }
                ui.monospace(UiRgbColor::from_color32(edited).to_string());
                if ui
                    .add_enabled(
                        role.override_color(&prefs.chat_palette).is_some(),
                        eframe::egui::Button::new(strings.reset),
                    )
                    .clicked()
                {
                    role.set_override_color(&mut prefs.chat_palette, None);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_appearance_patch::UiAppearancePatch;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Vec2;

    fn render_in_mode(mode: UiThemeMode, locale: Locale) {
        let ctx = Context::default();
        let prefs = UiAppearancePreferences {
            theme: mode,
            locale,
            ..Default::default()
        };
        UiAppearancePreferences::save(&ctx, &prefs);
        ctx.set_visuals(mode.visuals(false));
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 720.0))),
                ..Default::default()
            },
            |ui| {
                show_portal_theme_view(ui, PortalWindowId(0), PortalTabId(1));
                show_portal_chat_theme_view(ui, PortalWindowId(0), PortalTabId(1));
            },
        );
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn theme_and_chat_theme_pages_render_in_light_dark_and_french() {
        render_in_mode(UiThemeMode::Light, Locale::En);
        render_in_mode(UiThemeMode::Dark, Locale::Fr);
    }

    #[test]
    fn theme_page_renders_shell_theme_gallery_appearance_controls_and_resource_editor()
    -> eyre::Result<()> {
        use cloud_terrastodon_ui_shell::shell_theme_store::ShellThemeStore;
        use eframe::egui::Shape;
        use tempfile::TempDir;

        let dir = TempDir::new()?;
        let ctx = Context::default();
        ShellThemeStore::store_in_cache(&ctx, ShellThemeStore::load_from(dir.path().to_path_buf()));

        let draw_texts = |render: &dyn Fn(&mut Ui)| -> Vec<String> {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 720.0))),
                    ..Default::default()
                },
                render,
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };

        // Default tab surfaces ShellThemeViews inventory + built-in presets.
        let gallery_texts = draw_texts(&|ui| {
            let _ = show_portal_theme_view(ui, PortalWindowId(0), PortalTabId(1));
        });
        assert!(
            gallery_texts.iter().any(|t| t == "Teamy Slate"),
            "ShellThemeViews gallery should list Teamy Slate: {gallery_texts:?}"
        );
        assert!(
            gallery_texts.iter().any(|t| t == "Azure Portal Dark"),
            "ShellThemeViews gallery should list Azure Portal Dark: {gallery_texts:?}"
        );

        // Appearance controls preserve locale + chrome visibility settings.
        let appearance_texts = draw_texts(&|ui| {
            show_portal_appearance_controls(ui, PortalWindowId(0), PortalTabId(1));
        });
        assert!(
            appearance_texts.iter().any(|t| t == "Language"),
            "Appearance controls should include Language: {appearance_texts:?}"
        );

        // Theme resource detail view + ShellResourceHeader render cleanly for Teamy Slate.
        let detail_texts = draw_texts(&|ui| {
            let _ =
                theme_resource_header::<PortalTabTarget>(ui.ctx(), &ShellThemeId::teamy_slate())
                    .show(ui, |_| {});
            let _ = show_theme_resource_view::<PortalTabTarget>(
                ui,
                PortalWindowId(0),
                &ShellThemeId::teamy_slate(),
                ShellThemeSection::Typography,
            );
        });
        assert!(
            detail_texts.iter().any(|t| t == "Teamy Slate"),
            "Theme detail header should show Teamy Slate: {detail_texts:?}"
        );
        assert!(
            detail_texts.iter().any(|t| t == "Proportional font"),
            "Typography editor should surface font family controls: {detail_texts:?}"
        );
        Ok(())
    }

    #[test]
    fn ct_ui_json_patches_deserialize_and_apply_to_appearance_preferences() -> eyre::Result<()> {
        let mut prefs = UiAppearancePreferences::default();
        for json in [
            r#"{"theme":"Dark"}"#,
            r#"{"window_theme":[2,"Inherit"]}"#,
            r#"{"tab_locale":[7,{"Override":"Fr"}]}"#,
            r#"{"surface_visibility":{"chat.resend":"Always"}}"#,
        ] {
            let patch: UiAppearancePatch = facet_json::from_str(json)?;
            prefs.apply_patch(patch)?;
        }
        assert_eq!(prefs.theme, UiThemeMode::Dark);
        assert_eq!(
            prefs.effective_locale(PortalWindowId(0), Some(PortalTabId(7))),
            Locale::Fr
        );
        assert_eq!(
            prefs.effective_visibility(
                UiActionId::ChatResend,
                PortalWindowId(0),
                Some(PortalTabId(7)),
                None
            ),
            UiElementVisibility::Always
        );
        Ok(())
    }
}
