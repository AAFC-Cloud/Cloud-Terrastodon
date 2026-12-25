use crate::app::MyApp;
use crate::entra_user_subject::EntraUserSubject;
use crate::notebook_view::NotebookView;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::resource_output::format_label;
use std::borrow::Cow;

impl MyApp {
    pub(crate) fn portal_tab_title<'a>(&'a self, target: &'a PortalTabTarget) -> Cow<'a, str> {
        if let Some(display_id) = self.helix_ticket_display_id(self.tabs.active_id(), target) {
            return Cow::Borrowed(display_id);
        }
        self.portal_tab_title_in(&self.azure, target)
    }

    pub(crate) fn tab_rail_title_for<'a>(
        &'a self,
        tab: Option<PortalTabId>,
        target: &'a PortalTabTarget,
    ) -> Cow<'a, str> {
        let Some(tab_id) = tab else {
            return self.portal_tab_title(target);
        };
        if let Some(display_id) = self.helix_ticket_display_id(tab_id, target) {
            return Cow::Borrowed(display_id);
        }
        self.azure_content_for_tab(tab_id).map_or_else(
            || target.title(),
            |azure| self.portal_tab_title_in(azure, target),
        )
    }

    fn portal_tab_title_in<'a>(
        &'a self,
        azure: &'a PortalAzureContent,
        target: &'a PortalTabTarget,
    ) -> Cow<'a, str> {
        if let PortalTabTarget::Chat { id, view } = target
            && let Some(title) = self.agent_chat.chat_title(*id)
        {
            return Cow::Owned(format!("{} · {}", title, view.label()));
        }
        if let PortalTabTarget::Canvas { id, view } = target
            && let Some(title) = self.canvases.title(*id)
        {
            return if *view == crate::canvas::CanvasView::Editor {
                Cow::Borrowed(title)
            } else {
                Cow::Owned(format!("{title} · {}", view.label()))
            };
        }
        if let PortalTabTarget::Notebook { id, view } = target
            && let Some(title) = self.notebooks.title_for(*id)
        {
            return if *view == NotebookView::Editor {
                Cow::Borrowed(title)
            } else {
                Cow::Owned(format!("{title} · {}", view.label()))
            };
        }
        if let PortalTabTarget::AzureDevOpsProject {
            organization,
            project,
            view,
        } = target
            && let Some(name) = self.azure_devops_project_name_in(azure, organization, *project)
            && !name.trim().is_empty()
            && (!self.egui_config.demo_mode || !name.contains('@'))
        {
            return if *view == PortalAzureDevOpsProjectView::Overview {
                Cow::Borrowed(name)
            } else {
                Cow::Owned(format!("{name} · {}", view.label()))
            };
        }
        if let PortalTabTarget::AzureDevOpsPipeline {
            organization,
            project,
            definition_id,
            view,
        } = target
            && let Some(name) =
                self.azure_devops_pipeline_name_in(azure, organization, *project, *definition_id)
            && !name.trim().is_empty()
            && (!self.egui_config.demo_mode || !name.contains('@'))
        {
            return if *view == PortalAzureDevOpsPipelineView::RunHistory {
                Cow::Borrowed(name)
            } else {
                Cow::Owned(format!("{name} · {}", view.label()))
            };
        }
        if let PortalTabTarget::AzureDevOpsWorkItem {
            organization,
            project,
            id,
        } = target
            && let Some(name) =
                self.azure_devops_work_item_title_in(azure, organization, *project, *id)
            && !name.trim().is_empty()
            && (!self.egui_config.demo_mode || !name.contains('@'))
        {
            return Cow::Borrowed(name);
        }
        if let PortalTabTarget::AzureDevOpsPipelineRun(run) = target
            && let Some(build) = self.pipeline_run_build(azure, run)
        {
            return Cow::Owned(format!("Run #{}", build.build_number));
        }
        let directory_name = match target {
            PortalTabTarget::EntraUser(id) => azure.entra_directory.user_name(*id),
            PortalTabTarget::EntraGroup(id) => azure.entra_directory.group_name(*id),
            PortalTabTarget::AzureTenant(id) => self.tenant_manager.tenant_name(*id),
            PortalTabTarget::EntraAppRegistration(id) => {
                azure.entra_directory.app_registration_name(*id)
            }
            PortalTabTarget::EntraServicePrincipal(id) => azure
                .entra_directory
                .service_principal(*id)
                .map(|principal| principal.display_name.as_str())
                .filter(|_| !self.egui_config.demo_mode),
            _ => None,
        };
        if let PortalTabTarget::EntraGroupSection { group_id, section } = target {
            let name = azure.entra_directory.group_name(*group_id).filter(|name| {
                !name.trim().is_empty() && (!self.egui_config.demo_mode || !name.contains('@'))
            });
            if let Some(name) = name {
                return Cow::Owned(format!("{name} · {}", section.title()));
            }
        }
        if let PortalTabTarget::EntraUserSection {
            user: EntraUserSubject::Directory(id),
            section,
        } = target
            && let Some(name) = azure.entra_directory.user_name(*id).filter(|name| {
                !name.trim().is_empty() && (!self.egui_config.demo_mode || !name.contains('@'))
            })
        {
            return Cow::Owned(format!("{name} · {}", section.title()));
        }
        if let PortalTabTarget::EntraAppRegistrationSection { id, section } = target
            && let Some(name) = azure
                .entra_directory
                .app_registration_name(*id)
                .filter(|name| {
                    !name.trim().is_empty() && (!self.egui_config.demo_mode || !name.contains('@'))
                })
        {
            return Cow::Owned(format!("{name} · {}", section.title()));
        }
        if let Some(name) = directory_name.filter(|name| {
            !name.trim().is_empty() && (!self.egui_config.demo_mode || !name.contains('@'))
        }) {
            return Cow::Borrowed(name);
        }
        if let PortalTabTarget::ResourceOutput { resource, format } = target {
            return Cow::Owned(format!(
                "{} · {}",
                self.portal_tab_title_in(azure, &resource.overview()),
                format_label(*format)
            ));
        }
        if let PortalTabTarget::ScopeView { scope, view } = target {
            return Cow::Owned(format!(
                "{} · {}",
                self.portal_tab_title_in(azure, &scope.overview()),
                view.label()
            ));
        }
        if let PortalTabTarget::ManagementGroup(id) = target
            && let Some(title) = azure.management_group_title(id)
        {
            return Cow::Borrowed(title);
        }
        if let PortalTabTarget::Resource(id) = target
            && let Some(resource) = azure.inventory_resource(id)
        {
            return Cow::Borrowed(resource.display_name().unwrap_or(&resource.name));
        }
        if let PortalTabTarget::Subscription(id) = target {
            let name = azure
                .subscriptions
                .as_loaded()
                .and_then(|subscriptions| {
                    subscriptions
                        .iter()
                        .find(|subscription| subscription.id == *id)
                        .map(|subscription| subscription.name.as_str())
                })
                .or_else(|| {
                    azure
                        .resource_groups
                        .as_loaded()?
                        .values()
                        .find(|group| group.id.subscription_id == *id)
                        .map(|group| group.subscription_name.as_str())
                });
            if let Some(name) = name {
                return Cow::Borrowed(name);
            }
        }
        target.title()
    }
}
