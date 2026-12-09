use crate::portal_address::format_shell_command;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_cli::build::AzureDevOpsBuildShowArgs;
use facet::Facet;

/// A run and the pipeline history it was opened from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
pub struct PortalAzureDevOpsPipelineRunTarget {
    pub organization: AzureDevOpsOrganizationUrl,
    pub project: AzureDevOpsProjectId,
    pub definition_id: AzureDevOpsBuildDefinitionId,
    pub build_id: AzureDevOpsBuildId,
}

impl PortalAzureDevOpsPipelineRunTarget {
    pub fn pipeline(&self) -> PortalTabTarget {
        PortalAzureDevOpsPipelineView::RunHistory.target(
            &self.organization,
            self.project,
            self.definition_id,
        )
    }

    pub fn portal_url(&self) -> String {
        format!(
            "{}/{}/_build/results?buildId={}&view=results",
            self.organization.expanded_form().trim_end_matches('/'),
            self.project,
            self.build_id,
        )
    }

    pub fn cli_command(
        &self,
        authentication: AzureDevOpsAuthenticationArgs,
    ) -> eyre::Result<String> {
        format_shell_command(
            "ct az devops build show".to_owned(),
            &AzureDevOpsBuildShowArgs {
                organization: self.organization.clone(),
                project: self.project.into(),
                authentication,
                id: self.build_id,
                no_cache: false,
            },
        )
    }
}
