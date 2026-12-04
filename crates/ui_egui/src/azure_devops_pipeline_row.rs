use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionReference;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use facet::Facet;
use jiff::Timestamp;
use std::sync::Arc;

/// A pipeline inventory entry with the route for opening the definition.
#[derive(Debug, Facet)]
pub(crate) struct AzureDevOpsPipelineRow {
    pub definition: Arc<AzureDevOpsBuildDefinitionReference>,
    pub last_run: Option<Timestamp>,
    pub target: PortalTabTarget,
}

impl AzureDevOpsPipelineRow {
    pub fn new(
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition: Arc<AzureDevOpsBuildDefinitionReference>,
    ) -> Self {
        let last_run = definition
            .latest_build
            .as_ref()
            .or(definition.latest_completed_build.as_ref())
            .map(|build| build.queue_time);
        let target =
            PortalAzureDevOpsPipelineView::RunHistory.target(organization, project, definition.id);
        Self {
            definition,
            last_run,
            target,
        }
    }
}
