use crate::inheritance::Inheritance;
use crate::portal_pane::PortalPane;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use crate::shell_action_item::ShellActionItem;
use crate::shell_appearance_preferences::ShellAppearancePreferences;
use crate::shell_checkbox::ShellCheckbox;
use crate::shell_strings::ShellStrings;
use crate::sidebar_presentation::SidebarPresentation;
use crate::status_bar_presentation::StatusBarPresentation;
use crate::ui_appearance_scope::UiAppearanceScope;
use crate::ui_element_visibility::UiElementVisibility;
use eframe::egui::Context;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Popup;
use eframe::egui::PopupCloseBehavior;
use eframe::egui::Response;
use eframe::egui::Ui;
use facet::Facet;

/// Window preferences shared by the split menus, dock targets, status bar and
/// browser controls. A change to the split defaults never rewrites existing panes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
pub struct PortalNavigationPreferences {
    pub browser_tabs: SidebarPresentation,
    pub main_navigation: SidebarPresentation,
    pub resource_navigation: SidebarPresentation,
    pub toolbar_per_pane: bool,
    pub main_per_pane: bool,
    #[facet(default)]
    pub status_bar: StatusBarPresentation,
    #[facet(default)]
    pub status_bar_per_pane: bool,
    #[facet(default = true)]
    pub status_bar_work: bool,
    #[facet(default = true)]
    pub status_bar_logs: bool,
    pub back: bool,
    pub forward: bool,
    pub refresh: bool,
    pub home: bool,
    pub studio: bool,
    pub address: bool,
    pub address_format: bool,
    pub open_in_browser: bool,
    pub history: bool,
}

impl Default for PortalNavigationPreferences {
    fn default() -> Self {
        Self {
            browser_tabs: SidebarPresentation::Folded,
            main_navigation: SidebarPresentation::Folded,
            resource_navigation: SidebarPresentation::Folded,
            toolbar_per_pane: true,
            main_per_pane: true,
            status_bar: StatusBarPresentation::Docked,
            status_bar_per_pane: false,
            status_bar_work: true,
            status_bar_logs: true,
            back: true,
            forward: true,
            refresh: true,
            home: false,
            studio: true,
            address: true,
            address_format: true,
            open_in_browser: true,
            history: true,
        }
    }
}

impl PortalNavigationPreferences {
    #[must_use]
    pub fn new_split(&self, active: PortalTabId) -> PortalPane {
        PortalPane {
            active,
            navigation_bars_hidden: false,
            tabs_rail: self.browser_tabs.initial_state(),
            main_navigation: self.main_navigation.initial_state(),
            resource_navigation: self.resource_navigation.initial_state(),
        }
    }

    #[must_use]
    pub fn id() -> Id {
        Id::new("portal-navigation-preferences-v1")
    }

    /// egui persists strings in its own layout memory. Cache the decoded
    /// preferences alongside it so painting each pane only needs a copy.
    #[must_use]
    pub fn load(ctx: &Context) -> Self {
        ctx.data_mut(|data| {
            let id = Self::id();
            if let Some(current) = data.get_temp::<Self>(id) {
                return current;
            }
            let prefs = data
                .get_persisted::<String>(id)
                .and_then(|text| match facet_json::from_str::<Self>(&text) {
                    Ok(prefs) => Some(prefs),
                    Err(error) => {
                        tracing::warn!(%error, "Cannot restore navigation preferences");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(id, prefs);
            prefs
        })
    }

    pub fn save(ctx: &Context, prefs: Self) {
        ctx.data_mut(|data| {
            let id = Self::id();
            data.insert_temp(id, prefs);
            match facet_json::to_string(&prefs) {
                Ok(text) => data.insert_persisted(id, text),
                Err(error) => tracing::warn!(%error, "Cannot save navigation preferences"),
            }
        });
        ctx.request_repaint();
    }

    /// Default generic toolbar action toggles for shell hosts that do not
    /// supply host-specific actions (like Studio or Open in browser).
    #[must_use]
    pub fn default_toolbar_actions(strings: &'static ShellStrings) -> [ShellActionItem; 6] {
        [
            ShellActionItem {
                key: "toolbar.back",
                label: strings.back,
                default_visibility: UiElementVisibility::Always,
            },
            ShellActionItem {
                key: "toolbar.forward",
                label: strings.forward,
                default_visibility: UiElementVisibility::Always,
            },
            ShellActionItem {
                key: "toolbar.refresh",
                label: strings.refresh,
                default_visibility: UiElementVisibility::Always,
            },
            ShellActionItem {
                key: "toolbar.home",
                label: strings.home,
                default_visibility: UiElementVisibility::Hidden,
            },
            ShellActionItem {
                key: "toolbar.address",
                label: strings.address_bar,
                default_visibility: UiElementVisibility::Always,
            },
            ShellActionItem {
                key: "toolbar.history",
                label: strings.history,
                default_visibility: UiElementVisibility::Always,
            },
        ]
    }

    /// Default status-bar action toggles.
    #[must_use]
    pub fn default_status_bar_actions(strings: &'static ShellStrings) -> [ShellActionItem; 2] {
        [
            ShellActionItem {
                key: "status-bar.work",
                label: strings.background_work,
                default_visibility: UiElementVisibility::Always,
            },
            ShellActionItem {
                key: "status-bar.logs",
                label: strings.log_notices,
                default_visibility: UiElementVisibility::Always,
            },
        ]
    }

    #[must_use]
    pub fn legacy_visibility_by_key(&self, key: &str) -> Option<UiElementVisibility> {
        let flag = match key {
            "toolbar.back" => self.back,
            "toolbar.forward" => self.forward,
            "toolbar.refresh" => self.refresh,
            "toolbar.home" => self.home,
            "toolbar.studio" => self.studio,
            "toolbar.address" => self.address,
            "toolbar.address-format" => self.address_format,
            "toolbar.open-in-browser" => self.open_in_browser,
            "toolbar.history" => self.history,
            "status-bar.work" => self.status_bar_work,
            "status-bar.logs" => self.status_bar_logs,
            _ => return None,
        };
        Some(UiElementVisibility::from_legacy_bool(flag))
    }

    pub fn set_legacy_visibility_by_key(&mut self, key: &str, visible: bool) {
        match key {
            "toolbar.back" => self.back = visible,
            "toolbar.forward" => self.forward = visible,
            "toolbar.refresh" => self.refresh = visible,
            "toolbar.home" => self.home = visible,
            "toolbar.studio" => self.studio = visible,
            "toolbar.address" => self.address = visible,
            "toolbar.address-format" => self.address_format = visible,
            "toolbar.open-in-browser" => self.open_in_browser = visible,
            "toolbar.history" => self.history = visible,
            "status-bar.work" => self.status_bar_work = visible,
            "status-bar.logs" => self.status_bar_logs = visible,
            _ => {}
        }
    }

    fn edit(ui: &mut Ui, controls: impl FnOnce(&mut Self, &mut Ui)) {
        let previous = Self::load(ui.ctx());
        let mut prefs = previous;
        controls(&mut prefs, ui);
        if prefs != previous {
            Self::save(ui.ctx(), prefs);
        }
    }

    fn placement(&mut self, ui: &mut Ui) {
        let strings =
            ShellAppearancePreferences::load(ui.ctx()).strings(PortalWindowId::ROOT, None);
        ui.add(ShellCheckbox::new(
            &mut self.toolbar_per_pane,
            strings.browser_toolbar_per_split,
        ));
        ui.add(ShellCheckbox::new(
            &mut self.main_per_pane,
            strings.main_navigation_per_split,
        ));
        ui.add_enabled(
            self.status_bar == StatusBarPresentation::Docked,
            ShellCheckbox::new(&mut self.status_bar_per_pane, strings.status_bar_per_split),
        );
    }

    pub fn split_menu(ui: &mut Ui) {
        let strings =
            ShellAppearancePreferences::load(ui.ctx()).strings(PortalWindowId::ROOT, None);
        ui.menu_button(strings.split_settings, Self::split_settings);
    }

    pub fn split_settings(ui: &mut Ui) {
        let strings =
            ShellAppearancePreferences::load(ui.ctx()).strings(PortalWindowId::ROOT, None);
        Self::edit(ui, |prefs, ui| {
            prefs.placement(ui);
            ui.separator();
            Grid::new("status-bar-presentation").show(ui, |ui| {
                prefs.status_bar.picker(ui, strings.status_bar);
            });
            ui.separator();
            ui.strong(strings.new_split_panes);
            Grid::new("new-pane-navigation").show(ui, |ui| {
                prefs.browser_tabs.picker(ui, strings.browser_tabs);
                prefs.main_navigation.picker(ui, strings.main_navigation);
                prefs
                    .resource_navigation
                    .picker(ui, strings.resource_navigation);
            });
            ui.weak(strings.folded_collapsed_hint);
        });
    }

    /// The toolbar includes disabled controls and a text editor. Detect the
    /// secondary click within its bounds without intercepting normal edits,
    /// drag gestures or primary clicks on those child widgets.
    pub fn toolbar_context_menu_with(
        ui: &Ui,
        response: &Response,
        window_id: PortalWindowId,
        tab_id: Option<PortalTabId>,
        actions: &[ShellActionItem],
        extra_menu: impl FnOnce(&mut Ui),
    ) {
        let open = ui.rect_contains_pointer(response.rect)
            && ui.input(|input| input.pointer.secondary_clicked());
        Popup::menu(response)
            .at_pointer_fixed()
            .open_memory(open.then_some(true.into()))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let strings = ShellAppearancePreferences::load(ui.ctx()).strings(window_id, tab_id);
                Self::edit(ui, |prefs, ui| {
                    ui.strong(strings.browser_toolbar);
                    let mut appearance = ShellAppearancePreferences::load(ui.ctx());
                    let before_appearance = appearance.clone();
                    for action in actions {
                        let current = appearance.effective_visibility_by_key(
                            action.key,
                            action.default_visibility,
                            window_id,
                            tab_id,
                            Some(prefs),
                        );
                        let mut visible = current.is_always_inline();
                        if ui
                            .add(ShellCheckbox::new(&mut visible, action.label))
                            .changed()
                        {
                            prefs.set_legacy_visibility_by_key(action.key, visible);
                            appearance.set_visibility_by_key(
                                action.key,
                                UiAppearanceScope::Global,
                                Inheritance::Override(UiElementVisibility::from_legacy_bool(
                                    visible,
                                )),
                            );
                        }
                    }
                    if appearance != before_appearance {
                        ShellAppearancePreferences::save(ui.ctx(), &appearance);
                    }
                    ui.separator();
                    prefs.placement(ui);
                });
                ui.separator();
                extra_menu(ui);
            });
    }

    /// Configure status bar items, docked vs. floating presentation, and
    /// window vs. per-split placement from any secondary click on the bar.
    pub fn status_bar_context_menu_with(
        ui: &Ui,
        response: &Response,
        window_id: PortalWindowId,
        tab_id: Option<PortalTabId>,
        actions: &[ShellActionItem],
        extra_menu: impl FnOnce(&mut Ui),
    ) {
        let open = ui.rect_contains_pointer(response.rect)
            && ui.input(|input| input.pointer.secondary_clicked());
        Popup::menu(response)
            .at_pointer_fixed()
            .open_memory(open.then_some(true.into()))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let strings = ShellAppearancePreferences::load(ui.ctx()).strings(window_id, tab_id);
                Self::edit(ui, |prefs, ui| {
                    ui.strong(strings.status_bar);
                    let mut appearance = ShellAppearancePreferences::load(ui.ctx());
                    let before_appearance = appearance.clone();
                    for action in actions {
                        let current = appearance.effective_visibility_by_key(
                            action.key,
                            action.default_visibility,
                            window_id,
                            tab_id,
                            Some(prefs),
                        );
                        let mut visible = current.is_always_inline();
                        if ui
                            .add(ShellCheckbox::new(&mut visible, action.label))
                            .changed()
                        {
                            prefs.set_legacy_visibility_by_key(action.key, visible);
                            appearance.set_visibility_by_key(
                                action.key,
                                UiAppearanceScope::Global,
                                Inheritance::Override(UiElementVisibility::from_legacy_bool(
                                    visible,
                                )),
                            );
                        }
                    }
                    if appearance != before_appearance {
                        ShellAppearancePreferences::save(ui.ctx(), &appearance);
                    }
                    ui.separator();
                    for mode in [
                        StatusBarPresentation::Docked,
                        StatusBarPresentation::Floating,
                        StatusBarPresentation::Hidden,
                    ] {
                        ui.radio_value(&mut prefs.status_bar, mode, mode.label());
                    }
                    ui.separator();
                    prefs.placement(ui);
                });
                ui.separator();
                extra_menu(ui);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;

    #[test]
    fn legacy_persisted_preferences_default_status_bar_fields() -> eyre::Result<()> {
        let legacy_json = r#"{
            "browser_tabs":"Folded",
            "main_navigation":"Folded",
            "resource_navigation":"Folded",
            "toolbar_per_pane":true,
            "main_per_pane":true,
            "back":true,
            "forward":true,
            "refresh":true,
            "home":false,
            "studio":true,
            "address":true,
            "address_format":true,
            "open_in_browser":true,
            "history":true
        }"#;
        let decoded: PortalNavigationPreferences = facet_json::from_str(legacy_json)?;
        assert_eq!(decoded, PortalNavigationPreferences::default());
        Ok(())
    }

    #[test]
    fn changing_the_main_navigation_dropdown_persists_only_that_split_default() {
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = 0.);
        let frame = |events| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(740., 510.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.button("Shell")
                        .context_menu(PortalNavigationPreferences::split_settings);
                },
            );
            output.textures_delta.clear();
            output
        };
        let click = |label: &str, index: usize, button: PointerButton| {
            let output = frame(vec![]);
            let point = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .nth(index)
                .unwrap_or_else(|| {
                    panic!(
                        "No menu item {label} at {index} in {:?}",
                        output
                            .shapes
                            .iter()
                            .filter_map(|s| match &s.shape {
                                Shape::Text(t) => Some(t.galley.text()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                    )
                });
            let event = |pressed| Event::PointerButton {
                pos: point,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(point), event(true)]);
            frame(vec![event(false)]);
            frame(vec![]);
        };
        click("Shell", 0, PointerButton::Secondary);
        click("Folded", 1, PointerButton::Primary);
        click("Collapsed", 0, PointerButton::Primary);
        context.data_mut(|data| {
            data.remove::<PortalNavigationPreferences>(PortalNavigationPreferences::id())
        });
        assert_eq!(
            PortalNavigationPreferences::load(&context),
            PortalNavigationPreferences {
                main_navigation: SidebarPresentation::Collapsed,
                ..Default::default()
            }
        );
    }
}
