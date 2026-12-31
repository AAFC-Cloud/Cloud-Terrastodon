use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::sidebar_state::SidebarState;
use cloud_terrastodon_ui_shell::shell_theme_resource::ShellThemeResource;
use eframe::egui::Align2;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::DragAndDrop;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

pub(crate) const NAVIGATION_PAGES: [(PortalPage, &str); 21] = [
    (PortalPage::Home, "home"),
    (PortalPage::Favorites, "favorites"),
    (PortalPage::Resources, "resources"),
    (PortalPage::Subscriptions, "subscriptions"),
    (PortalPage::ResourceGroups, "resource-groups"),
    (PortalPage::Tags, "tags"),
    (PortalPage::ManagementGroups, "management-groups"),
    (PortalPage::StorageAccounts, "storage-accounts"),
    (PortalPage::ContainerRegistries, "container-registries"),
    (PortalPage::KeyVaults, "key-vaults"),
    (PortalPage::Entra, "entra"),
    (PortalPage::Pim, "pim"),
    (PortalPage::AzureDevOpsOrganizations, "devops-organizations"),
    (PortalPage::HelixServers, "helix"),
    (PortalPage::Auditing, "auditing"),
    (PortalPage::SHELL_HOME, "shell"),
    (PortalPage::Excalidraw, "excalidraw"),
    (PortalPage::StartingPoints, "starting-points"),
    (PortalPage::SelectedItems, "selected-items"),
    (PortalPage::WorkDirs, "work-directories"),
    (PortalPage::FileDrop, "import-files"),
];

fn navigation_order(saved: &[String]) -> Vec<(PortalPage, &'static str)> {
    let mut items = NAVIGATION_PAGES.to_vec();
    items.sort_by_key(|(_, key)| {
        saved
            .iter()
            .position(|item| {
                item.as_str() == *key
                    || (*key == "shell"
                        && matches!(item.as_str(), "notebooks" | "agent-chat" | "mods"))
            })
            .unwrap_or(usize::MAX)
    });
    items
}

impl MyApp {
    pub(crate) fn main_navigation_state(&self, pane: PortalPaneId) -> SidebarState {
        if self.tabs.navigation.main_per_pane {
            self.tabs.pane_main_navigation(pane)
        } else {
            let window = self.tabs.active_window();
            if window.is_root() {
                self.navigation
            } else {
                self.tabs.window_navigation(window)
            }
        }
    }

    pub(crate) fn set_main_navigation_state(&mut self, pane: PortalPaneId, state: SidebarState) {
        if self.tabs.navigation.main_per_pane {
            self.tabs.set_pane_main_navigation(pane, state);
        } else {
            let window = self.tabs.active_window();
            if window.is_root() {
                self.navigation = state;
            } else {
                self.tabs.set_window_navigation(window, state);
            }
        }
    }

    pub fn portal_navigation(&mut self, ui: &mut Ui) {
        let pane = self.tabs.active_pane();
        let mut sidebar = self.main_navigation_state(pane);
        let sidebar_fill = ShellThemeResource::active(ui).palette.sidebar_color();
        sidebar.show(
            ui,
            Id::new((
                "portal_navigation",
                self.tabs.navigation.main_per_pane.then_some(pane),
            )),
            "main navigation",
            200.0,
            Frame::new().fill(sidebar_fill),
            |ui, expanded| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.spacing_mut().button_padding = Vec2::new(12.0, 8.0);
                ScrollArea::vertical().show(ui, |ui| {
                    let id = Id::new("portal_navigation_order");
                    let saved: Vec<String> = ui
                        .ctx()
                        .data_mut(|data| data.get_persisted(id))
                        .unwrap_or_default();
                    let mut items = navigation_order(&saved);
                    let mut moved = None;
                    for (page, key) in &items {
                        if let Some((source, before)) = ui
                            .push_id(key, |ui| {
                                self.portal_navigation_item(ui, *page, expanded, id)
                            })
                            .inner
                        {
                            moved = Some((source, *page, before));
                        }
                    }
                    if let Some((source, target, before)) = moved
                        && let Some(source) = items.iter().position(|(page, _)| *page == source)
                    {
                        let item = items.remove(source);
                        if let Some(target) = items.iter().position(|(page, _)| *page == target) {
                            items.insert(target + usize::from(!before), item);
                            let saved: Vec<_> =
                                items.iter().map(|(_, key)| (*key).to_owned()).collect();
                            ui.ctx().data_mut(|data| data.insert_persisted(id, saved));
                        }
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    let destinations = self.nav_worker.current.clone();
                    for item in destinations.iter() {
                        let entry = &item.entry;
                        let Some(address) = &entry.address else {
                            continue;
                        };
                        if !entry.presentation.visible {
                            continue;
                        }
                        let key = &entry.key;
                        let label = &entry.presentation.label;
                        let icon = &entry.presentation.icon;
                        let text = if expanded {
                            format!("{icon}  {label}")
                        } else {
                            icon.clone()
                        };
                        let response = ui
                            .push_id((key, address.to_string()), |ui| {
                                ui.add_sized(
                                    [ui.available_width(), 40.0],
                                    Button::new(text).truncate().frame(false),
                                )
                            })
                            .inner
                            .tooltip_above(item.diagnostic.as_ref().unwrap_or(label));
                        if let Some(open) =
                            PortalTabOpen::from_navigation_response(&response, || {
                                PortalTabTarget::Operation {
                                    owner: key.clone(),
                                    address: Box::new(address.clone()),
                                }
                            })
                        {
                            open.apply(self);
                        }
                    }
                    if let Some(error) = &self.nav_worker.error {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            if expanded { error } else { "!" },
                        )
                        .tooltip_above(error);
                        if expanded && ui.small_button("Dismiss").clicked() {
                            self.nav_worker.error = None;
                        }
                    }
                    let page = PortalPage::About;
                    let icon = Image::new(page_icon(page)).fit_to_exact_size(Vec2::splat(20.0));
                    let response = ui.add_sized(
                        [ui.available_width(), 40.0],
                        if expanded {
                            Button::image_and_text(icon, page.title()).truncate()
                        } else {
                            Button::image(icon)
                        }
                        .frame(false)
                        .selected(self.current_page().is_about_section())
                        .sense(Sense::click_and_drag()),
                    );
                    let response = if DragAndDrop::has_any_payload(ui.ctx()) {
                        response
                    } else {
                        response.tooltip_above("About Cloud Terrastodon")
                    };
                    if let Some(action) = PortalTabOpen::from_navigation_response(&response, || {
                        PortalTabTarget::Page(page)
                    }) {
                        action.apply(self);
                    }
                });
            },
        );
        self.set_main_navigation_state(pane, sidebar);
    }

    fn portal_navigation_item(
        &mut self,
        ui: &mut Ui,
        page: PortalPage,
        expanded: bool,
        list: Id,
    ) -> Option<(PortalPage, bool)> {
        let (_, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 40.0),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                ui.is_enabled(),
                page.main_navigation_title(),
            )
        });
        if let Some(diagnostic) = NAVIGATION_PAGES
            .iter()
            .position(|(p, _)| *p == page)
            .and_then(|i| self.nav_worker.current.get(i))
            .and_then(|item| item.diagnostic.as_deref())
        {
            response.clone().tooltip_above(diagnostic);
        }
        let current = self.current_page();
        let active = current == page
            || (page == PortalPage::Entra && current.is_entra())
            || (page == PortalPage::Auditing && current.is_audit_section())
            || (page == PortalPage::Pim && current.is_pim_section())
            || (page == PortalPage::SHELL_HOME && current.is_shell_section());
        if active || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(response.rect, 0.0, {
                let palette = ShellThemeResource::active(ui).palette;
                if active {
                    palette.selected_color()
                } else {
                    palette.hover_color()
                }
            });
        }
        let icon_rect = Rect::from_center_size(
            response.rect.left_center() + Vec2::new(22.0, 0.0),
            Vec2::splat(20.0),
        );
        Image::new(page_icon(page)).paint_at(ui, icon_rect);
        if expanded {
            ui.painter().with_clip_rect(response.rect).text(
                response.rect.left_center() + Vec2::new(44.0, 0.0),
                Align2::LEFT_CENTER,
                if page == PortalPage::Pim {
                    "PIM".to_owned()
                } else if let Some(item) = NAVIGATION_PAGES
                    .iter()
                    .position(|(p, _)| *p == page)
                    .and_then(|i| self.nav_worker.current.get(i))
                {
                    let p = &item.entry.presentation;
                    match &p.badge {
                        Some(b) => format!("{} ({b})", p.label),
                        None => p.label.clone(),
                    }
                } else {
                    page.main_navigation_title().to_owned()
                },
                FontId::proportional(13.0),
                ui.visuals().text_color(),
            );
        }
        if active {
            ui.painter().rect_filled(
                Rect::from_min_size(response.rect.min, Vec2::new(3.0, response.rect.height())),
                0.0,
                Color32::from_rgb(0, 120, 212),
            );
        }
        let mut moved = None;
        if let Some(drag) = response.dnd_hover_payload::<PortalNavigationDrag>()
            && drag.reorder_list == Some(list)
            && let Some(PortalTabTarget::Page(source)) =
                drag.open().map(PortalTabOpen::target).cloned()
            && source != page
            && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
        {
            let before = pointer.y < response.rect.center().y;
            ui.painter().hline(
                response.rect.x_range(),
                if before {
                    response.rect.top()
                } else {
                    response.rect.bottom()
                },
                Stroke::new(2.0, Color32::from_rgb(0, 120, 212)),
            );
            if response
                .dnd_release_payload::<PortalNavigationDrag>()
                .is_some()
            {
                moved = Some((source, before));
            }
        }
        let response = if DragAndDrop::has_any_payload(ui.ctx()) {
            response
        } else {
            response.tooltip_above(page.main_navigation_title())
        };
        if let Some(action) = PortalTabOpen::from_navigation_item(
            &response,
            || PortalTabTarget::Page(page),
            |drag| {
                drag.title = page.main_navigation_title().to_owned();
                drag.source_tab = Some(self.tabs.active_id());
                drag.reorder_list = Some(list);
            },
        ) {
            action.apply(self);
        }
        moved
    }
}

#[test]
fn shell_keeps_the_earliest_saved_chat_or_notebook_position_including_mods() {
    let saved = ["mods", "notebooks", "home", "agent-chat", "resources"].map(str::to_owned);
    let order = navigation_order(&saved);
    assert_eq!(order[0], (PortalPage::SHELL_HOME, "shell"));
    assert_eq!(order[1].0, PortalPage::Home);
    assert!(!order.iter().any(|(page, _)| *page == PortalPage::Mods));
    assert_eq!(
        order
            .iter()
            .filter(|(page, _)| page.is_shell_section())
            .count(),
        1
    );
}
