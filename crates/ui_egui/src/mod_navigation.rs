use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_toggle;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::Ui;

pub(crate) fn show_mod_section(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget) {
    let pane = app.tabs.active_pane();
    let tab = app.tabs.active_id();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    if !sidebar.collapsed_vertically {
        let expanded = sidebar.expanded;
        let open = Panel::left(ui.make_persistent_id(("mod-navigation", tab)))
            .exact_size(if expanded { 174.0 } else { 44.0 })
            .resizable(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                sidebar_expansion_toggle(ui, &mut sidebar.expanded, "mod navigation");
                sidebar_vertical_collapse_toggle(
                    ui,
                    &mut sidebar.collapsed_vertically,
                    "mod navigation",
                );
                let mut open = None;
                for (label, destination, icon) in [
                    (
                        "Mod list",
                        PortalTabTarget::Page(PortalPage::Mods),
                        page_icon(PortalPage::Mods),
                    ),
                    (
                        "Add mod",
                        PortalTabTarget::ModAdd,
                        eframe::egui::include_image!("../assets/add-mod.svg"),
                    ),
                ] {
                    if let Some(action) =
                        navigation_tile(ui, label, icon, *target == destination, expanded, || {
                            destination
                        })
                    {
                        open = Some(action);
                    }
                }
                open
            })
            .inner;
        app.tabs.set_pane_resource_navigation(pane, sidebar);
        if let Some(open) = open
            && open.apply(app)
        {
            return;
        }
    }

    let page = &mut app.mods;
    let next = CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| ui.push_id(tab, |ui| page.show(ui, target)).inner)
        .inner;
    if let Some(next) = next {
        PortalTabOpen::Current(next).apply(app);
    }
}
