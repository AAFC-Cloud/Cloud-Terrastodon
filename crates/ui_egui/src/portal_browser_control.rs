use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
pub(crate) use cloud_terrastodon_ui_shell::portal_browser_control::PortalBrowserControl;
use eframe::egui::Response;
use eframe::egui::Ui;

pub(crate) trait PortalBrowserControlCloudExt {
    fn ct_destination(self, tabs: &PortalTabs) -> Option<PortalTabTarget>;
    fn show_ct(self, ui: &mut Ui, enabled: bool, tabs: &PortalTabs) -> Response;
}

impl PortalBrowserControlCloudExt for PortalBrowserControl {
    fn ct_destination(self, tabs: &PortalTabs) -> Option<PortalTabTarget> {
        self.destination(tabs, Some(PortalTabTarget::Page(PortalPage::History)))
    }

    fn show_ct(self, ui: &mut Ui, enabled: bool, tabs: &PortalTabs) -> Response {
        let response = self.show_button(ui, enabled);
        if response.enabled() && !matches!(self, Self::Refresh) {
            PortalNavigationDrag::register(
                &response,
                || self.ct_destination(tabs).map(PortalTabOpen::Current),
                |_| {},
            );
        }
        response
    }
}
