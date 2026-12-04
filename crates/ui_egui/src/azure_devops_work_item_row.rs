use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use facet::Facet;
use std::sync::Arc;

/// A work item in a project inventory with its CT detail destination.
#[derive(Debug, Clone, Facet)]
pub(crate) struct AzureDevOpsWorkItemRow {
    pub item: Arc<AzureDevOpsWorkItem>,
    pub target: PortalTabTarget,
}

impl AzureDevOpsWorkItemRow {
    pub fn new(
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        item: Arc<AzureDevOpsWorkItem>,
    ) -> Self {
        Self {
            target: PortalTabTarget::AzureDevOpsWorkItem {
                organization: Box::new(organization.clone()),
                project,
                id: item.id,
            },
            item,
        }
    }
}
