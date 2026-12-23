use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_demo_mode::show_demo_mode;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_theme_ui::show_portal_chat_theme;
use crate::portal_theme_ui::show_portal_theme;
use crate::portal_typography;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_state::SidebarState;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;

pub(crate) fn show_portal_about(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget) {
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let destination = about_navigation(ui, target, &mut sidebar);
    app.tabs.set_pane_resource_navigation(pane, sidebar);
    match destination {
        Some(PortalTabOpen::Current(target)) => {
            app.navigate_current_tab(target);
            return;
        }
        Some(open) => {
            if open.apply(app) {
                return;
            }
        }
        None => {}
    }

    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| {
            let appearance = UiAppearancePreferences::load(ui.ctx());
            let strings = appearance.strings(app.tabs.active_window(), Some(app.tabs.active_id()));
            let heading = match target {
                PortalTabTarget::Page(page) => strings.page_title(*page).to_owned(),
                _ => app.portal_tab_title(target).into_owned(),
            };
            ui.label(RichText::new(heading).strong().size(22.0));
            ui.add_space(12.0);
            match target {
                PortalTabTarget::Page(PortalPage::Theme) => show_portal_theme(app, ui),
                PortalTabTarget::Page(PortalPage::ChatTheme) => show_portal_chat_theme(app, ui),
                PortalTabTarget::Page(PortalPage::Logs) => app.show_portal_logs(ui),
                PortalTabTarget::Page(PortalPage::BackgroundWork) => app.show_background_work(ui),
                PortalTabTarget::Page(PortalPage::Accounts) => app.show_accounts_page(ui),
                PortalTabTarget::Page(PortalPage::DemoMode) => show_demo_mode(app, ui),
                PortalTabTarget::Page(PortalPage::AzureTenants) => {
                    app.show_azure_tenants_page(ui, None)
                }
                PortalTabTarget::AzureTenant(id) => app.show_azure_tenants_page(ui, Some(*id)),
                _ => {
                    ui.label(&app.app_info);
                    ui.add_space(10.0);
                    ui.hyperlink_to("GitHub", "https://github.com/AAFC-Cloud/Cloud-Terrastodon");
                    ui.add_space(10.0);
                    ui.collapsing("Allo font license", |ui| {
                        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            ui.label(portal_typography::LICENSE);
                        });
                    });
                }
            }
        });
}

fn about_navigation(
    ui: &mut Ui,
    current: &PortalTabTarget,
    sidebar: &mut SidebarState,
) -> Option<PortalTabOpen> {
    sidebar.show_resource(
        ui,
        "about navigation",
        174.0,
        Frame::NONE,
        |ui, show_labels| {
            let mut destination = None;
            for page in [
                PortalPage::About,
                PortalPage::Logs,
                PortalPage::BackgroundWork,
                PortalPage::Accounts,
                PortalPage::AzureTenants,
                PortalPage::Theme,
                PortalPage::ChatTheme,
                PortalPage::DemoMode,
            ] {
                if let Some(open) = navigation_tile(
                    ui,
                    page.title(),
                    page_icon(page),
                    *current == PortalTabTarget::Page(page),
                    show_labels,
                    || PortalTabTarget::Page(page),
                ) {
                    destination = Some(open);
                }
            }
            destination
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::UiBuilder;
    use eframe::egui::Vec2;

    #[test]
    fn resource_edge_resizes_and_crosses_both_label_states_in_one_drag() {
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::PointerButton;
        use eframe::egui::pos2;

        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = 0.0);
        let mut sidebar = SidebarState::expanded();
        let mut draw = |events| {
            let mut width = 0.0;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(760.0, 440.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let before = ui.available_width();
                    assert!(
                        about_navigation(
                            ui,
                            &PortalTabTarget::Page(PortalPage::Logs),
                            &mut sidebar
                        )
                        .is_none()
                    );
                    width = before - ui.available_width();
                },
            );
            output.textures_delta.clear();
            (width, sidebar.expanded)
        };
        let edge = |width| pos2(width, 120.0);
        let button = |width, pressed| Event::PointerButton {
            pos: edge(width),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let (start, _) = draw(vec![]);
        draw(vec![Event::PointerMoved(edge(start)), button(start, true)]);
        let (wide, _) = draw(vec![Event::PointerMoved(edge(255.0))]);
        assert!((wide - 255.0).abs() < 2.0, "resized to {wide}");
        draw(vec![Event::PointerMoved(edge(25.0))]);
        let (compact, labels) = draw(vec![]);
        assert!(
            !labels && (compact - 44.0).abs() < 2.0,
            "{compact} wide with labels={labels}"
        );
        draw(vec![Event::PointerMoved(edge(216.0))]);
        draw(vec![Event::PointerMoved(edge(235.0)), button(235.0, false)]);
        let (restored, labels) = draw(vec![]);
        assert!(
            labels && (restored - 235.0).abs() < 2.0,
            "{restored} wide with labels={labels}"
        );
    }

    #[test]
    fn compact_navigation_tooltip_clears_the_top_of_its_item() {
        use eframe::egui::Event;
        use eframe::egui::pos2;

        let context = Context::default();
        context.global_style_mut(|style| {
            style.animation_time = 0.0;
            style.interaction.tooltip_delay = 0.0;
            style.interaction.show_tooltips_only_when_still = false;
        });
        let mut sidebar = SidebarState::icons_only();
        let mut draw = |events| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(760.0, 440.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    about_navigation(ui, &PortalTabTarget::Page(PortalPage::Logs), &mut sidebar);
                },
            );
            output.textures_delta.clear();
            output
        };
        draw(vec![]);
        draw(vec![Event::PointerMoved(pos2(18.0, 90.0))]);
        draw(vec![]);
        let frame = draw(vec![]);
        let bounds = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == PortalPage::Logs.title() => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("hover label for the icon");
        assert!(
            bounds.bottom() < 66.0,
            "tooltip overlaps or follows the row {bounds:?}"
        );
    }

    #[test]
    fn logs_and_background_work_can_render_their_navigation_together() {
        let context = Context::default();
        context.options_mut(|options| options.warn_on_id_clash = true);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(650.0, 530.0))),
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            let mut sidebar = SidebarState::expanded();
            for (page, top) in [(PortalPage::Logs, 0.0), (PortalPage::BackgroundWork, 265.0)] {
                let bounds = Rect::from_min_size(Pos2::new(0.0, top), Vec2::new(650.0, 265.0));
                let mut pane =
                    ui.new_child(UiBuilder::new().id_salt(page.title()).max_rect(bounds));
                about_navigation(&mut pane, &PortalTabTarget::Page(page), &mut sidebar);
            }
        });
        output.textures_delta.clear();

        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let Shape::Text(text) = &clipped.shape {
                    Some(text.galley.text())
                } else {
                    None
                }
            })
            .collect();
        for page in [
            PortalPage::About,
            PortalPage::Accounts,
            PortalPage::AzureTenants,
            PortalPage::DemoMode,
        ] {
            assert_eq!(
                labels
                    .iter()
                    .filter(|&&label| label == page.title())
                    .count(),
                2
            );
        }
        assert!(!labels.iter().any(|label| label.contains("use of Panel ID")));
    }
}
