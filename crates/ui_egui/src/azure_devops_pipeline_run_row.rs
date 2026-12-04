use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure_devops::AzureDevOpsBuild;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use facet::Facet;
use std::sync::Arc;

/// A run history row with a native destination for the run number.
#[derive(Debug, Facet)]
pub(crate) struct AzureDevOpsPipelineRunRow {
    pub build: Arc<AzureDevOpsBuild>,
    pub target: PortalTabTarget,
}

impl AzureDevOpsPipelineRunRow {
    pub fn new(
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        build: Arc<AzureDevOpsBuild>,
    ) -> Self {
        Self {
            target: PortalTabTarget::AzureDevOpsPipelineRun(Box::new(
                PortalAzureDevOpsPipelineRunTarget {
                    organization: organization.clone(),
                    project,
                    definition_id,
                    build_id: build.id,
                },
            )),
            build,
        }
    }
}
