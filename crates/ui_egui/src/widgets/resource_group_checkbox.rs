use crate::app::MyApp;
use crate::icons::page_icon_clicked;
use crate::portal_page::PortalPage;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Ui;
use tracing::debug;

pub fn draw_resource_group_checkbox(
    app: &mut MyApp,
    ui: &mut Ui,
    resource_group: &AzureResourceGroup,
) {
    ui.horizontal(|ui| {
        let checked = app.checkbox_for(&resource_group.id);
        if page_icon_clicked(ui, PortalPage::ResourceGroups) {
            debug!("Clicked on resource_group icon");
            *checked ^= true;
        }

        ui.add(ShellCheckbox::new(checked, resource_group.name.as_str()));
    });
}
