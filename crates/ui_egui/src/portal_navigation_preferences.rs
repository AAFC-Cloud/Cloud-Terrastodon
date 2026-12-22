use crate::portal_pane::PortalPane;
use crate::portal_tab_id::PortalTabId;
use crate::sidebar_presentation::SidebarPresentation;
use eframe::egui::Context;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Popup;
use eframe::egui::PopupCloseBehavior;
use eframe::egui::Response;
use eframe::egui::Ui;
use facet::Facet;

/// Window preferences shared by the split menus, dock targets and browser
/// controls. A change to the split defaults never rewrites existing panes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
pub(crate) struct PortalNavigationPreferences {
    pub browser_tabs: SidebarPresentation,
    pub main_navigation: SidebarPresentation,
    pub resource_navigation: SidebarPresentation,
    pub toolbar_per_pane: bool,
    pub main_per_pane: bool,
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
    pub(crate) fn new_split(&self, active: PortalTabId) -> PortalPane {
        PortalPane {
            active,
            tabs_rail: self.browser_tabs.initial_state(),
            main_navigation: self.main_navigation.initial_state(),
            resource_navigation: self.resource_navigation.initial_state(),
        }
    }

    fn id() -> Id {
        Id::new("portal-navigation-preferences-v1")
    }

    /// egui persists strings in its own layout memory. Cache the decoded
    /// preferences alongside it so painting each pane only needs a copy.
    pub(crate) fn load(ctx: &Context) -> Self {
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

    fn edit(ui: &mut Ui, controls: impl FnOnce(&mut Self, &mut Ui)) {
        let previous = Self::load(ui.ctx());
        let mut prefs = previous;
        controls(&mut prefs, ui);
        if prefs != previous {
            ui.data_mut(|data| {
                let id = Self::id();
                data.insert_temp(id, prefs);
                match facet_json::to_string(&prefs) {
                    Ok(text) => data.insert_persisted(id, text),
                    Err(error) => tracing::warn!(%error, "Cannot save navigation preferences"),
                }
            });
            ui.ctx().request_repaint();
        }
    }

    fn placement(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.toolbar_per_pane, "Browser toolbar per split");
        ui.checkbox(&mut self.main_per_pane, "Main navigation per split");
    }

    pub(crate) fn split_menu(ui: &mut Ui) {
        ui.menu_button("Split settings", Self::split_settings);
    }

    pub(crate) fn split_settings(ui: &mut Ui) {
        Self::edit(ui, |prefs, ui| {
            prefs.placement(ui);
            ui.separator();
            ui.strong("New split panes");
            Grid::new("new-pane-navigation").show(ui, |ui| {
                prefs.browser_tabs.picker(ui, "Browser tabs");
                prefs.main_navigation.picker(ui, "Main navigation");
                prefs.resource_navigation.picker(ui, "Resource navigation");
            });
            ui.weak("Folded shows icons. Collapsed hides the strip.");
        });
    }

    /// The toolbar includes disabled controls and a text editor. Detect the
    /// secondary click within its bounds without intercepting normal edits,
    /// drag gestures or primary clicks on those child widgets.
    pub(crate) fn toolbar_context_menu(ui: &Ui, response: &Response) {
        let open = ui.rect_contains_pointer(response.rect)
            && ui.input(|input| input.pointer.secondary_clicked());
        Popup::menu(response)
            .at_pointer_fixed()
            .open_memory(open.then_some(true.into()))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                Self::edit(ui, |prefs, ui| {
                    ui.strong("Browser toolbar");
                    ui.checkbox(&mut prefs.back, "Back");
                    ui.checkbox(&mut prefs.forward, "Forward");
                    ui.checkbox(&mut prefs.refresh, "Refresh");
                    ui.checkbox(&mut prefs.home, "Home");
                    ui.checkbox(&mut prefs.studio, "Studio");
                    ui.checkbox(&mut prefs.address, "Address bar");
                    ui.checkbox(&mut prefs.address_format, "Address format");
                    ui.checkbox(&mut prefs.open_in_browser, "Open in browser");
                    ui.checkbox(&mut prefs.history, "History");
                    ui.separator();
                    prefs.placement(ui);
                });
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
        // Read the persisted representation, excluding the live cache.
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
