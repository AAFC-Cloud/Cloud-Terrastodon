use crate::app::MyApp;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_page::PortalPage;
use crate::portal_resource_scope::network_security_group_id;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::ResourceType;
use cloud_terrastodon_excalidraw::CanvasIconKey;
use cloud_terrastodon_excalidraw::CanvasImageMime;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_iconography::SvgIcon;
use cloud_terrastodon_iconography_azure::AzureAllResourcesIcon;
use cloud_terrastodon_iconography_azure::AzureContainerRegistryIcon;
use cloud_terrastodon_iconography_azure::AzureKeyVaultIcon;
use cloud_terrastodon_iconography_azure::AzureManagementGroupIcon;
use cloud_terrastodon_iconography_azure::AzureResourceGroupIcon;
use cloud_terrastodon_iconography_azure::AzureStorageAccountIcon;
use cloud_terrastodon_iconography_azure::AzureSubscriptionIcon;
use cloud_terrastodon_iconography_azure::AzureVirtualNetworkIcon;
use cloud_terrastodon_iconography_azure::icon_for_resource_type;
use cloud_terrastodon_iconography_azure_devops::AzureDevOpsOrganizationIcon;
use cloud_terrastodon_ui_shell::reflected_value::ReflectedValue;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::load::Bytes;
use std::borrow::Cow;

pub(crate) fn canvas_icon_image(key: CanvasIconKey) -> eyre::Result<Image<'static>> {
    let (mime, bytes) = key.artwork()?;
    let extension = if mime == CanvasImageMime::Svg {
        "svg"
    } else {
        "png"
    };
    Ok(Image::from_bytes(
        format!("bytes://ct-icon-{key}.{extension}"),
        bytes,
    ))
}

pub(crate) fn icon_preview(ui: &mut Ui, cell: ReflectedValue<'_>) {
    let Some(key) = cell.get::<CanvasIconKey>() else {
        return;
    };
    match canvas_icon_image(*key) {
        Ok(image) => {
            ui.add(image.fit_to_exact_size(Vec2::splat(23.)))
                .on_hover_text(key.to_string());
        }
        Err(error) => {
            ui.label(RichText::new("Unavailable").color(ui.visuals().error_fg_color))
                .on_hover_text(format!("{error:#}"));
        }
    }
}

pub(crate) fn devops_icon() -> ImageSource<'static> {
    svg_source(&AzureDevOpsOrganizationIcon)
}

pub(crate) const fn navigation_icon(icon: NavigationIcon) -> ImageSource<'static> {
    ImageSource::Bytes {
        uri: Cow::Borrowed(icon.uri),
        bytes: Bytes::Static(icon.bytes),
    }
}

pub const DEVOPS_PROJECT_ICON: ImageSource = navigation_icon(NavigationIcon::DEVOPS_PROJECTS);
pub(crate) const HELIX_ICON: ImageSource = navigation_icon(NavigationIcon::BMC_HELIX);
pub(crate) const HELIX_WORK_ORDER_ICON: ImageSource =
    navigation_icon(NavigationIcon::SELECTED_ITEMS);
pub(crate) const HELIX_TICKETS_ICON: ImageSource =
    navigation_icon(NavigationIcon::DEVOPS_WORK_ITEMS);
pub const ABOUT_ICON: ImageSource = navigation_icon(NavigationIcon::ABOUT);
pub const TAG_ICON: ImageSource = navigation_icon(NavigationIcon::TAG);
pub const TAGS_ICON: ImageSource = navigation_icon(NavigationIcon::TAGS);
pub(crate) const ACCESS_CONTROL_ICON: ImageSource = navigation_icon(NavigationIcon::ACCESS_CONTROL);
pub(crate) const ACTIVITY_LOG_ICON: ImageSource = navigation_icon(NavigationIcon::ACTIVITY_LOG);
pub(crate) const AGENT_CHAT_ICON: ImageSource = navigation_icon(NavigationIcon::AGENT_CHAT);
pub(crate) const STORAGE_EXPLORER_ICON: ImageSource =
    navigation_icon(NavigationIcon::WORK_DIRECTORIES);
pub(crate) const BUDGETS_ICON: ImageSource = navigation_icon(NavigationIcon::LIMITS);
pub(crate) const COST_ANALYSIS_ICON: ImageSource = ImageSource::Bytes {
    uri: Cow::Borrowed("bytes://ct-ui/cost-analysis.svg"),
    bytes: Bytes::Static(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <rect x="3" y="13" width="4" height="8" rx="1" fill="#54aef0"/>
  <rect x="10" y="9" width="4" height="12" rx="1" fill="#0078d4"/>
  <rect x="17" y="4" width="4" height="17" rx="1" fill="#008272"/>
  <path d="M3 10.5 9.5 6.5 14.5 8 20.5 2.5" stroke="#005ba1" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##,
    ),
};
pub(crate) const COST_ALERTS_ICON: ImageSource = ImageSource::Bytes {
    uri: Cow::Borrowed("bytes://ct-ui/cost-alerts.svg"),
    bytes: Bytes::Static(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M12 3a6 6 0 0 0-6 6v4.2L4.2 16a1 1 0 0 0 .8 1.6h14a1 1 0 0 0 .8-1.6L18 13.2V9a6 6 0 0 0-6-6Z" fill="#0078d4"/>
  <path d="M9.6 19a2.6 2.6 0 0 0 4.8 0" stroke="#005ba1" stroke-width="2" stroke-linecap="round"/>
  <circle cx="18" cy="6" r="3.2" fill="#d83b01"/>
</svg>"##,
    ),
};
pub(crate) const INVOICES_ICON: ImageSource = ImageSource::Bytes {
    uri: Cow::Borrowed("bytes://ct-ui/invoices.svg"),
    bytes: Bytes::Static(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M5 2.5h10l4 4V21.5l-2.3-1.4-2.3 1.4-2.4-1.4-2.4 1.4-2.3-1.4L5 21.5V2.5Z" fill="#0078d4"/>
  <path d="M15 2.5v4h4" fill="#54aef0"/>
  <path d="M8.5 10h7M8.5 13.5h7M8.5 17h4.5" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##,
    ),
};

/// Adapt the shared embedded SVG catalogue to egui's image cache. Packaged SVG
/// bytes stay borrowed; egui rasterizes each URI at the requested display size.
fn svg_source(icon: &dyn SvgIcon) -> ImageSource<'static> {
    ImageSource::Bytes {
        uri: format!("bytes://ct-icons/{}/{}.svg", icon.category(), icon.name()).into(),
        bytes: match icon.svg() {
            Cow::Borrowed(svg) => Bytes::Static(svg.as_bytes()),
            Cow::Owned(svg) => Bytes::from(svg.into_bytes()),
        },
    }
}

pub fn resource_icon(kind: &ResourceType) -> ImageSource<'static> {
    svg_source(icon_for_resource_type(kind).unwrap_or(&AzureAllResourcesIcon))
}

pub(crate) fn portal_target_icon(app: &MyApp, target: &PortalTabTarget) -> ImageSource<'static> {
    portal_target_icon_in(Some(&app.azure), target)
}

pub(crate) fn portal_target_icon_in(
    azure: Option<&PortalAzureContent>,
    target: &PortalTabTarget,
) -> ImageSource<'static> {
    match target {
        PortalTabTarget::Resource(id) => {
            if let Some(group) = network_security_group_id(id) {
                return resource_icon(&group.resource_type);
            }
            azure
                .and_then(|azure| azure.inventory_resource(id))
                .map_or_else(
                    || page_icon(PortalPage::Resources),
                    |resource| resource_icon(&resource.kind),
                )
        }
        PortalTabTarget::ResourcesOfType(kind) => resource_icon(kind),
        PortalTabTarget::ScopeView {
            view: PortalScopeView::ActivityLog,
            ..
        } => ACTIVITY_LOG_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::Tags,
            ..
        } => TAG_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::StorageExplorer,
            ..
        }
        | PortalTabTarget::StorageContainer(_) => STORAGE_EXPLORER_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::Networking,
            ..
        } => networking_icon(),
        PortalTabTarget::ScopeView {
            view: PortalScopeView::CostAnalysis,
            ..
        } => COST_ANALYSIS_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::CostAlerts,
            ..
        } => COST_ALERTS_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::Budgets,
            ..
        } => BUDGETS_ICON,
        PortalTabTarget::ScopeView {
            view: PortalScopeView::Invoices,
            ..
        } => INVOICES_ICON,
        PortalTabTarget::ScopeView { scope, .. } => portal_target_icon_in(azure, &scope.overview()),
        PortalTabTarget::ResourceOutput { resource, .. } => {
            portal_target_icon_in(azure, &resource.overview())
        }
        PortalTabTarget::AzureDevOpsProject { view, .. } => view.icon(),
        PortalTabTarget::AzureDevOpsPipeline { view, .. } => view.icon(),
        PortalTabTarget::AzureDevOpsPipelineRun(_) => {
            PortalAzureDevOpsProjectView::Pipelines.icon()
        }
        PortalTabTarget::AzureDevOpsWorkItem { .. } => {
            PortalAzureDevOpsProjectView::WorkItems.icon()
        }
        PortalTabTarget::AzureDevOpsOrganization {
            view:
                PortalAzureDevOpsOrganizationView::Projects
                | PortalAzureDevOpsOrganizationView::Project(_),
            ..
        } => DEVOPS_PROJECT_ICON,
        PortalTabTarget::AzureDevOpsOrganization {
            view: PortalAzureDevOpsOrganizationView::Users,
            ..
        } => page_icon(PortalPage::EntraUsers),
        PortalTabTarget::HelixServer { view, .. } => view.icon(),
        PortalTabTarget::EntraGroupSection { section, .. } => section.icon(),
        PortalTabTarget::EntraUserSection { section, .. } => section.icon(),
        PortalTabTarget::EntraAppRegistrationSection { section, .. } => section.icon(),
        PortalTabTarget::EntraServicePrincipal(_) => {
            navigation_icon(NavigationIcon::IAM_SERVICE_PRINCIPAL)
        }
        PortalTabTarget::Chat { view, .. } => view.icon(),
        PortalTabTarget::Notebook { view, .. } => view.icon(),
        target => page_icon(target.page()),
    }
}

pub(crate) fn networking_icon() -> ImageSource<'static> {
    svg_source(&AzureVirtualNetworkIcon)
}

pub(crate) fn page_icon_clicked(ui: &mut Ui, page: PortalPage) -> bool {
    ui.add(
        Image::new(page_icon(page))
            .fit_to_exact_size(Vec2::splat(ui.spacing().icon_width))
            .sense(Sense::click()),
    )
    .clicked()
}

pub fn page_icon(page: PortalPage) -> ImageSource<'static> {
    match page {
        PortalPage::Favorites => navigation_icon(NavigationIcon::FAVORITES),
        PortalPage::Home => navigation_icon(NavigationIcon::HOME),
        PortalPage::Resources | PortalPage::PimAzureResources => svg_source(&AzureAllResourcesIcon),
        PortalPage::Subscriptions => svg_source(&AzureSubscriptionIcon),
        PortalPage::ResourceGroups => svg_source(&AzureResourceGroupIcon),
        PortalPage::ManagementGroups => svg_source(&AzureManagementGroupIcon),
        PortalPage::StorageAccounts => svg_source(&AzureStorageAccountIcon),
        PortalPage::ContainerRegistries => svg_source(&AzureContainerRegistryIcon),
        PortalPage::KeyVaults => svg_source(&AzureKeyVaultIcon),
        PortalPage::Entra | PortalPage::PimEntraRoles => {
            navigation_icon(NavigationIcon::ENTRA_DIRECTORY)
        }
        PortalPage::EntraUsers | PortalPage::EntraMyUser => {
            navigation_icon(NavigationIcon::ENTRA_USER)
        }
        PortalPage::EntraGroups => navigation_icon(NavigationIcon::ENTRA_GROUP),
        PortalPage::EntraAppRegistrations => {
            navigation_icon(NavigationIcon::ENTRA_APP_REGISTRATIONS)
        }
        PortalPage::AzureDevOpsOrganizations => devops_icon(),
        PortalPage::HelixServers => HELIX_ICON,
        PortalPage::Accounts => navigation_icon(NavigationIcon::STARTING_POINTS),
        PortalPage::DemoMode => ACCESS_CONTROL_ICON,
        PortalPage::AzureTenants => svg_source(&AzureManagementGroupIcon),
        PortalPage::StartingPoints => navigation_icon(NavigationIcon::STARTING_POINTS),
        PortalPage::SelectedItems => navigation_icon(NavigationIcon::SELECTED_ITEMS),
        PortalPage::WorkDirs => navigation_icon(NavigationIcon::WORK_DIRECTORIES),
        PortalPage::Mods => navigation_icon(NavigationIcon::MODS),
        PortalPage::Registry => navigation_icon(NavigationIcon::REGISTRY),
        PortalPage::FileDrop => navigation_icon(NavigationIcon::IMPORT_FILES),
        PortalPage::Logs => navigation_icon(NavigationIcon::LOGS),
        PortalPage::BackgroundWork => navigation_icon(NavigationIcon::SELECTED_ITEMS),
        PortalPage::About => ABOUT_ICON,
        PortalPage::Theme => ABOUT_ICON,
        PortalPage::ChatTheme => AGENT_CHAT_ICON,
        PortalPage::History => navigation_icon(NavigationIcon::HISTORY),
        PortalPage::Tags => TAGS_ICON,
        PortalPage::Auditing => navigation_icon(NavigationIcon::AUDITING),
        PortalPage::Excalidraw => navigation_icon(NavigationIcon::EXCALIDRAW),
        PortalPage::Notebooks => navigation_icon(NavigationIcon::NOTEBOOK),
        PortalPage::NotebookExamples => navigation_icon(NavigationIcon::STARTING_POINTS),
        PortalPage::AgentChat => AGENT_CHAT_ICON,
        PortalPage::AgentChatModels => navigation_icon(NavigationIcon::MODEL),
        PortalPage::AgentChatTools => navigation_icon(NavigationIcon::RULES),
        PortalPage::AgentChatPrompt => navigation_icon(NavigationIcon::LOGS),
        PortalPage::ShellCommands => navigation_icon(NavigationIcon::SHELL),
        PortalPage::AzureDevOpsAudit => devops_icon(),
        PortalPage::StorageAccountAudit => svg_source(&AzureStorageAccountIcon),
        PortalPage::Pim => navigation_icon(NavigationIcon::PIM),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_excalidraw::CanvasIcon;
    use eyre::Result;

    #[test]
    fn every_page_icon_is_available_in_the_canvas_picker() -> Result<()> {
        let icons = CanvasIcon::search("")?;
        for page in PortalPage::ALL {
            let ImageSource::Bytes { bytes, .. } = page_icon(page) else {
                panic!("Expected embedded artwork for {page:?}");
            };
            assert!(
                icons
                    .iter()
                    .any(|icon| icon.key.artwork().unwrap().1 == bytes.as_ref()),
                "Missing picker artwork for {page:?}"
            );
        }
        Ok(())
    }
}
