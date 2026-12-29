use crate::app::MyApp;
use crate::portal_browser_control::PortalBrowserControl;
use crate::portal_browser_control::PortalBrowserControlCloudExt;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_omnibox::PortalOmnibox;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::portal_window_id::PortalWindowId;
use crate::ui_action_id::UiActionId;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use cloud_terrastodon_ui_shell::shell_theme_resource::ShellThemeResource;
use eframe::egui::Align;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::Panel;
use eframe::egui::PointerButton;
use eframe::egui::Rect;
use eframe::egui::Response;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::Vec2;

impl MyApp {
    pub(crate) fn handle_history_input(&mut self, ui: &Ui) {
        let (back, forward) = ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::ALT, Key::ArrowLeft)
                || (!self.tabs.is_split() && input.pointer.button_pressed(PointerButton::Extra1));
            let forward = input.consume_key(Modifiers::ALT, Key::ArrowRight)
                || (!self.tabs.is_split() && input.pointer.button_pressed(PointerButton::Extra2));
            (back, forward)
        });
        if back {
            self.step_portal_history(true);
        } else if forward {
            self.step_portal_history(false);
        }
    }

    /// Side mouse buttons belong to the pane under the pointer even if
    /// keyboard focus is still in another tab.
    pub(crate) fn handle_pane_history_buttons(&mut self, ui: &Ui, tab: PortalTabId) {
        if self.work_item_leave.is_some()
            || !self.tabs.is_split()
            || !ui.rect_contains_pointer(ui.max_rect())
        {
            return;
        }
        let (back, forward) = ui.input(|input| {
            (
                input.pointer.button_pressed(PointerButton::Extra1),
                input.pointer.button_pressed(PointerButton::Extra2),
            )
        });
        if (back || forward)
            && let Some(index) = self.tabs.index_of(tab)
        {
            self.tabs.select(index);
            self.sync_azure_content();
            self.step_portal_history(back);
        }
    }

    fn step_portal_history(&mut self, back: bool) {
        if back
            && matches!(
                self.tabs.active(),
                PortalTabTarget::Page(PortalPage::Accounts)
            )
            && self.account_manager.showing_details()
        {
            self.account_manager.open();
            return;
        }
        let (visits, current) = self.tabs.history();
        if back && current > 0 {
            self.navigate_portal_history(PortalTabs::back);
        } else if !back && current + 1 < visits.len() {
            self.navigate_portal_history(PortalTabs::forward);
        }
    }

    pub(crate) fn jump_portal_history(&mut self, position: usize) -> bool {
        let (visits, current) = self.tabs.history();
        position != current
            && position < visits.len()
            && self.navigate_portal_history(move |tabs| tabs.go_to(position))
    }

    fn navigate_portal_history(
        &mut self,
        navigate: impl FnOnce(&mut PortalTabs) -> bool + 'static,
    ) -> bool {
        let tab = self.tabs.active_id();
        self.confirm_work_item_leave([tab], move |app| {
            if app.select_tab_for_navigation(tab) && navigate(&mut app.tabs) {
                app.record_portal_visit();
                app.after_history_navigation();
            }
        })
    }

    pub(crate) fn after_history_navigation(&mut self) {
        self.azure.resource_search.clear();
        self.retain_open_tab_data();
    }

    pub(crate) fn portal_browser_toolbar(&mut self, ui: &mut Ui, focused: bool) -> Rect {
        let window_id = self.tabs.active_window();
        let tab_id = self.tabs.active_id();
        let (rect, menu_open) = toolbar_panel(ui, window_id, Some(tab_id), |ui| {
            let target = self.tabs.active().clone();
            self.show_portal_browser_toolbar(ui, &target, focused);
        });
        if let Some(open) = menu_open {
            open.apply(self);
        }
        rect
    }

    fn show_portal_browser_toolbar(
        &mut self,
        ui: &mut Ui,
        target: &PortalTabTarget,
        focused: bool,
    ) {
        let can_refresh = self.tabs.navigation.refresh && self.can_refresh_portal_view(target);
        // Drafts belong to their tab, including when switching between one
        // toolbar per window and one per pane.
        let id = Id::new((
            "omnibox",
            self.tabs.active_id(),
            self.tabs
                .tab(self.tabs.active_id())
                .map(|tab| tab.meta.generation),
        ));
        let mut omnibox = ui
            .data_mut(|d| d.remove_temp::<PortalOmnibox>(id))
            .unwrap_or_default();
        if focused {
            omnibox.shortcuts(ui);
        }
        let (action, submit) = omnibox.with_toolbar(ui, id, |ui, omnibox| {
            let (action, address) = browser_toolbar_row(
                ui,
                &self.tabs,
                omnibox,
                can_refresh,
                self.account_manager.showing_details(),
            );
            let submit = address.is_some_and(|rect| {
                let mut editor = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("address", self.tabs.active_id()))
                        .max_rect(rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                self.show_portal_address(&mut editor, target, omnibox)
            });
            (action, submit)
        });
        if let Some((target, search)) = omnibox.submission(ui, submit) {
            // Leave confirmation may run later. Retain the edit until navigation commits.
            ui.data_mut(|d| d.insert_temp(id, omnibox));
            let ctx = ui.ctx().clone();
            self.navigate_tab_with(target, move |app, _| {
                ctx.data_mut(|d| d.remove::<PortalOmnibox>(id));
                app.azure.resource_search = search;
            });
            return;
        }
        if let Some(error) = &omnibox.error
            && ui
                .horizontal_wrapped(|ui| {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                    ui.small_button("Dismiss").clicked()
                })
                .inner
        {
            omnibox.error = None;
        }
        if omnibox.draft.is_some() || omnibox.studio {
            ui.data_mut(|d| d.insert_temp(id, omnibox));
        }
        let Some((control, response)) = action else {
            return;
        };
        if !matches!(control, PortalBrowserControl::Refresh)
            && PortalTabOpen::opens_in_background(&response)
        {
            if let Some(destination) = control.ct_destination(&self.tabs) {
                self.open_background_tab(destination);
            }
            return;
        }
        match control {
            PortalBrowserControl::Back => self.step_portal_history(true),
            PortalBrowserControl::Forward => self.step_portal_history(false),
            PortalBrowserControl::Refresh => {
                if response.clicked() {
                    self.refresh_portal_view(ui, target);
                }
            }
            PortalBrowserControl::Home => {
                self.navigate_current_tab(PortalTabTarget::Page(PortalPage::Home));
            }
            PortalBrowserControl::History => {
                self.navigate_current_tab(PortalTabTarget::Page(PortalPage::History));
            }
        }
    }
}

fn toolbar_panel(
    ui: &mut Ui,
    window_id: PortalWindowId,
    tab_id: Option<PortalTabId>,
    controls: impl FnOnce(&mut Ui),
) -> (Rect, Option<PortalTabOpen>) {
    let fill = ShellThemeResource::active(ui).palette.chrome_bar_color();
    let toolbar = Panel::top(ui.make_persistent_id("portal_browser_toolbar"))
        .resizable(false)
        .frame(
            Frame::new()
                .fill(fill)
                .inner_margin(Margin::symmetric(6, 2)),
        )
        .show(ui, controls);
    let strings = UiAppearancePreferences::load(ui.ctx()).strings(window_id, tab_id);
    let actions: Vec<_> = crate::ui_action_surface::UiActionSurface::BrowserToolbar
        .actions()
        .into_iter()
        .map(
            |descriptor| cloud_terrastodon_ui_shell::shell_action_item::ShellActionItem {
                key: descriptor.id.key(),
                label: descriptor.id.label(strings),
                default_visibility: descriptor.default_visibility,
            },
        )
        .collect();
    let mut menu_open = None;
    PortalNavigationPreferences::toolbar_context_menu_with(
        ui,
        &toolbar.response,
        window_id,
        tab_id,
        &actions,
        |ui| {
            if let Some(link) =
                crate::portal_theme_ui::show_appearance_menu_links(ui, window_id, tab_id, false)
            {
                menu_open = Some(link);
            }
        },
    );
    (toolbar.response.rect, menu_open)
}

/// Fit the address editor to the space after the visible controls. When
/// there is too little room, move it and History together to a second row.
fn browser_toolbar_row(
    ui: &mut Ui,
    tabs: &PortalTabs,
    omnibox: &mut PortalOmnibox,
    can_refresh: bool,
    account_details: bool,
) -> (Option<(PortalBrowserControl, Response)>, Option<Rect>) {
    let prefs = tabs.navigation;
    let appearance = UiAppearancePreferences::load(ui.ctx());
    let window_id = tabs.active_window();
    let tab_id = Some(tabs.active_id());
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    let show = |action: UiActionId| {
        appearance
            .effective_visibility(action, window_id, tab_id, Some(&prefs))
            .is_inline(hovered)
    };
    let strings = appearance.strings(window_id, tab_id);
    let (visits, current) = tabs.history();
    let target = tabs.active();
    let mut action = None;
    let mut address = None;
    let height = PortalBrowserControl::SIZE;
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(height);
        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
        ui.spacing_mut().interact_size.y = height;
        for (control, visible, enabled) in [
            (
                PortalBrowserControl::Back,
                show(UiActionId::ToolbarBack),
                current > 0
                    || (account_details
                        && matches!(target, PortalTabTarget::Page(PortalPage::Accounts))),
            ),
            (
                PortalBrowserControl::Forward,
                show(UiActionId::ToolbarForward),
                current + 1 < visits.len(),
            ),
            (
                PortalBrowserControl::Refresh,
                show(UiActionId::ToolbarRefresh),
                can_refresh,
            ),
            (
                PortalBrowserControl::Home,
                show(UiActionId::ToolbarHome),
                *target != PortalTabTarget::Page(PortalPage::Home),
            ),
        ] {
            if visible {
                let response = control.show_ct(ui, enabled, tabs);
                if response.clicked() || response.middle_clicked() {
                    action = Some((control, response));
                }
            }
        }
        if (show(UiActionId::ToolbarStudio) || omnibox.studio)
            && ui
                .selectable_label(omnibox.studio, strings.studio)
                .clicked()
        {
            let expression = match target {
                PortalTabTarget::Operation { address, .. } => Some(address.to_string()),
                _ => None,
            };
            omnibox.toggle_studio(expression);
            ui.ctx().request_repaint();
        }
        let show_address =
            !omnibox.studio && (show(UiActionId::ToolbarAddress) || omnibox.editing());
        let show_history = show(UiActionId::ToolbarHistory);
        if show_address || show_history {
            let remaining = ui.available_size_before_wrap().x;
            let history_width = if show_history {
                height + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let preferred = history_width + if show_address { 150.0 } else { 0.0 };
            let width = if remaining < preferred {
                ui.available_width()
            } else {
                remaining
            };
            ui.allocate_ui_with_layout(
                Vec2::new(width, height),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if show_history {
                        let response = PortalBrowserControl::History.show_ct(
                            ui,
                            *target != PortalTabTarget::Page(PortalPage::History),
                            tabs,
                        );
                        if response.clicked() || response.middle_clicked() {
                            action = Some((PortalBrowserControl::History, response));
                        }
                    }
                    if show_address && ui.available_width() > 0.0 {
                        address = Some(
                            ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), height),
                                Sense::hover(),
                            )
                            .0,
                        );
                    }
                },
            );
        }
    });
    (action, address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_split_side::PortalSplitSide;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use eframe::egui::TextEdit;
    use eframe::egui::pos2;
    use eframe::egui::vec2;

    #[test]
    fn split_toolbars_keep_their_history_and_wrap_before_clipping_the_address() {
        let ctx = Context::default();
        let mut tabs = PortalTabs::default();
        let left = tabs.active_id();
        tabs.navigate_current(PortalTabTarget::Page(PortalPage::Resources));
        let right = tabs.open_in_split(
            PortalTabTarget::Page(PortalPage::Logs),
            tabs.active_pane(),
            PortalSplitSide::Right,
        );
        tabs.navigate_current(PortalTabTarget::Page(PortalPage::BackgroundWork));
        assert!(tabs.back());
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 420.))),
                ..Default::default()
            },
            |ui| {
                for (tab, x, width) in [(left, 0., 736.), (right, 740., 272.)] {
                    tabs.set_active_for_render(tab);
                    let bounds = Rect::from_min_size(pos2(x, 0.), vec2(width, 420.));
                    let mut pane = ui.new_child(UiBuilder::new().id_salt(tab).max_rect(bounds));
                    pane.shrink_clip_rect(bounds);
                    let (rect, _) =
                        toolbar_panel(&mut pane, PortalWindowId::ROOT, Some(tab), |ui| {
                            let (_, address) = browser_toolbar_row(
                                ui,
                                &tabs,
                                &mut PortalOmnibox::default(),
                                true,
                                false,
                            );
                            let address = address.unwrap();
                            assert!(
                                bounds.contains_rect(address),
                                "address {address:?} outside {bounds:?}"
                            );
                            assert!(address.width() > 150.0, "address {address:?}");
                            if tab == left {
                                assert_eq!(
                                    PortalBrowserControl::Back.ct_destination(&tabs),
                                    Some(PortalTabTarget::Page(PortalPage::Home))
                                );
                                assert_eq!(
                                    PortalBrowserControl::Forward.ct_destination(&tabs),
                                    None
                                );
                            } else {
                                assert_eq!(PortalBrowserControl::Back.ct_destination(&tabs), None);
                                assert_eq!(
                                    PortalBrowserControl::Forward.ct_destination(&tabs),
                                    Some(PortalTabTarget::Page(PortalPage::BackgroundWork))
                                );
                            }
                        });
                    assert!(bounds.contains_rect(rect));
                    assert_eq!(rect.height() > 50., tab == right, "panel {rect:?}");
                }
            },
        );
        output.textures_delta.clear();
    }

    #[test]
    fn right_click_on_an_address_edits_visibility_and_placement_independently() {
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.);
        let run = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(620., 510.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let _ = toolbar_panel(ui, PortalWindowId::ROOT, None, |ui| {
                        let mut address = "ct example".to_owned();
                        ui.add(TextEdit::singleline(&mut address).desired_width(f32::INFINITY));
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let click = |pos, button| {
            let event = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(vec![Event::PointerMoved(pos), event(true)]);
            run(vec![event(false)]);
            run(vec![])
        };
        run(vec![]);
        let mut output = click(pos2(60., 10.), PointerButton::Secondary);
        for label in ["Home", "Browser toolbar per split"] {
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing toolbar setting {label}"));
            output = click(pos, PointerButton::Primary);
        }
        let prefs = PortalNavigationPreferences::load(&ctx);
        assert!(prefs.home && !prefs.toolbar_per_pane && prefs.main_per_pane);
    }
}
