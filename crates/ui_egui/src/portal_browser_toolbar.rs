use crate::app::MyApp;
use crate::portal_browser_control::PortalBrowserControl;
use crate::portal_omnibox::PortalOmnibox;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::sidebar_expansion_toggle::sidebar_vertical_expand_button;
use cloud_terrastodon_shell::OperationAddress;
use eframe::egui::Align;
use eframe::egui::Key;
use eframe::egui::Layout;
use eframe::egui::Modifiers;
use eframe::egui::PointerButton;
use eframe::egui::Ui;
use eframe::egui::Vec2;

impl MyApp {
    pub(crate) fn handle_history_input(&mut self, ui: &Ui) {
        if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::H)) {
            self.navigate(PortalPage::History);
            return;
        }
        let (back, forward) = ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::ALT, Key::ArrowLeft)
                || input.pointer.button_pressed(PointerButton::Extra1);
            let forward = input.consume_key(Modifiers::ALT, Key::ArrowRight)
                || input.pointer.button_pressed(PointerButton::Extra2);
            (back, forward)
        });
        if back {
            self.step_portal_history(true);
        } else if forward {
            self.step_portal_history(false);
        }
    }

    fn step_portal_history(&mut self, back: bool) {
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
                app.after_history_navigation();
            }
        })
    }

    pub(crate) fn after_history_navigation(&mut self) {
        self.azure.resource_search.clear();
        self.retain_open_tab_data();
    }

    /// Render browser navigation and the address and resource search field.
    pub(crate) fn show_portal_browser_toolbar(&mut self, ui: &mut Ui, target: &PortalTabTarget) {
        let (visits, current) = self.tabs.history();
        let can_go_back = current > 0;
        let can_go_forward = current + 1 < visits.len();
        let can_refresh = self.can_refresh_portal_view(target);
        let can_go_home = *target != PortalTabTarget::Page(PortalPage::Home);
        let can_open_history = *target != PortalTabTarget::Page(PortalPage::History);

        let id = ui.make_persistent_id((
            "omnibox",
            self.tabs.active_id(),
            self.tabs
                .tab(self.tabs.active_id())
                .map(|tab| tab.ui.generation),
        ));
        let mut omnibox = ui
            .data_mut(|d| d.remove_temp::<PortalOmnibox>(id))
            .unwrap_or_default();
        omnibox.shortcuts(ui);
        let mut submit = omnibox.studio && ui.push_id(id, |ui| omnibox.show_studio(ui)).inner;
        let action = ui
            .allocate_ui_with_layout(
                Vec2::new(ui.available_width(), PortalBrowserControl::SIZE),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if self.navigation_collapsed_vertically {
                        sidebar_vertical_expand_button(
                            ui,
                            &mut self.navigation_collapsed_vertically,
                            "main navigation",
                            false,
                        );
                    }
                    let mut action = None;
                    for (control, enabled) in [
                        (PortalBrowserControl::Back, can_go_back),
                        (PortalBrowserControl::Forward, can_go_forward),
                        (PortalBrowserControl::Refresh, can_refresh),
                        (PortalBrowserControl::Home, can_go_home),
                    ] {
                        if matches!(control, PortalBrowserControl::Forward) && !enabled {
                            continue;
                        }
                        let response = control.show(ui, enabled);
                        if response.clicked() || response.middle_clicked() {
                            action = Some((control, response));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let response = PortalBrowserControl::History.show(ui, can_open_history);
                        if response.clicked() || response.middle_clicked() {
                            action = Some((PortalBrowserControl::History, response));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            if ui.selectable_label(omnibox.studio, "Studio").clicked() {
                                let expression = match target {
                                    PortalTabTarget::Operation { address, .. } => {
                                        Some(address.to_string())
                                    }
                                    _ => None,
                                };
                                omnibox.toggle_studio(expression);
                                ui.ctx().request_repaint();
                            }
                            if !omnibox.studio {
                                submit = ui
                                    .push_id(id, |ui| {
                                        self.show_portal_address(ui, target, &mut omnibox)
                                    })
                                    .inner;
                            }
                        });
                    });
                    action
                },
            )
            .inner;

        if submit {
            if let Some(command) = omnibox.command() {
                match command
                    .parse::<OperationAddress>()
                    .and_then(|address| Ok((address.resolve()?.1, address)))
                {
                    Ok((stage, address)) => {
                        self.navigate_tab_with(
                            PortalTabTarget::Operation {
                                owner: stage.operation_name,
                                address: Box::new(address),
                            },
                            |app, _| app.azure.resource_search.clear(),
                        );
                        return;
                    }
                    Err(error) => omnibox.error = Some(format!("{error:#}")),
                }
            } else {
                let search = omnibox.search();
                self.navigate_tab_with(
                    PortalTabTarget::Page(PortalPage::Resources),
                    move |app, _| app.azure.resource_search = search,
                );
                return;
            }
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
            let (visits, current) = self.tabs.history();
            let destination = match control {
                PortalBrowserControl::Back => current
                    .checked_sub(1)
                    .and_then(|position| visits.get(position))
                    .cloned(),
                PortalBrowserControl::Forward => visits.get(current + 1).cloned(),
                PortalBrowserControl::Home => Some(PortalTabTarget::Page(PortalPage::Home)),
                PortalBrowserControl::History => Some(PortalTabTarget::Page(PortalPage::History)),
                PortalBrowserControl::Refresh => None,
            };
            if let Some(destination) = destination {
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
                self.navigate(PortalPage::History);
            }
        }
    }
}
