use crate::azure_devops_pipeline_run_row::AzureDevOpsPipelineRunRow;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionSecurityReport;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionSecurityRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionYaml;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionYamlGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListLimit;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use std::borrow::Cow;
use std::sync::Arc;

/// Data for a pipeline section. Settings and Variables share the same definition.
#[derive(Debug)]
pub(crate) enum AzureDevOpsPipelineData {
    Runs(Vec<AzureDevOpsPipelineRunRow>),
    Security(AzureDevOpsBuildDefinitionSecurityReport),
    Definition(Arc<AzureDevOpsBuildDefinition>),
    Yaml(AzureDevOpsBuildDefinitionYaml),
}

impl AzureDevOpsPipelineData {
    pub(crate) async fn load(
        view: PortalAzureDevOpsPipelineView,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        auth_selection: AzureDevOpsAuthSelection,
        refresh: bool,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Self> {
        match view {
            PortalAzureDevOpsPipelineView::RunHistory => AzureDevOpsBuildListRequest {
                org_url: Cow::Borrowed(organization),
                project: project.into(),
                definitions: vec![definition_id],
                auth_selection,
                status: None,
                result: None,
                branch: None,
                limit: Some(AzureDevOpsBuildListLimit::DEFAULT),
            }
            .execute(executor)
            .with_invalidation(refresh)
            .await
            .map(|builds| {
                Self::Runs(
                    builds
                        .into_iter()
                        .map(|build| {
                            AzureDevOpsPipelineRunRow::new(
                                organization,
                                project,
                                definition_id,
                                build,
                            )
                        })
                        .collect(),
                )
            }),
            PortalAzureDevOpsPipelineView::Security => AzureDevOpsBuildDefinitionSecurityRequest {
                org_url: Cow::Borrowed(organization),
                project_id: project,
                definition_id,
                auth_selection,
            }
            .execute(executor)
            .with_invalidation(refresh)
            .await
            .map(Self::Security),
            PortalAzureDevOpsPipelineView::Settings | PortalAzureDevOpsPipelineView::Variables => {
                AzureDevOpsBuildDefinitionGetRequest {
                    org_url: Cow::Borrowed(organization),
                    project: project.into(),
                    definition_id,
                    auth_selection,
                    revision: None,
                }
                .execute(executor)
                .with_invalidation(refresh)
                .await
                .map(Self::Definition)
            }
            PortalAzureDevOpsPipelineView::Yaml(branch) => {
                AzureDevOpsBuildDefinitionYamlGetRequest {
                    org_url: Cow::Borrowed(organization),
                    project: project.into(),
                    definition_id,
                    auth_selection,
                    branch,
                    refresh,
                }
                .execute(executor)
                .await
                .map(Self::Yaml)
            }
        }
    }
}
