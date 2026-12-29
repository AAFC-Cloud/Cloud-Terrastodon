use crate::icons::navigation_icon;
use crate::portal_address::format_shell_command;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListLimit;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_cli::build::definition::AzureDevOpsBuildDefinitionVariablesArgs;
use cloud_terrastodon_azure_devops_cli::build::definition::security::AzureDevOpsBuildDefinitionSecurityArgs;
use cloud_terrastodon_azure_devops_cli::build::definition::show::AzureDevOpsBuildDefinitionShowArgs;
use cloud_terrastodon_azure_devops_cli::build::definition::yaml::AzureDevOpsBuildDefinitionYamlArgs;
use cloud_terrastodon_azure_devops_cli::build::list::AzureDevOpsBuildListArgs;
use cloud_terrastodon_iconography::NavigationIcon;
use eframe::egui::ImageSource;
use eyre::Result;
use facet::Facet;

/// The addressable sections of a build pipeline, including a YAML branch when selected.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Facet)]
#[repr(C)]
pub enum PortalAzureDevOpsPipelineView {
    RunHistory,
    Security,
    Settings,
    Yaml(Option<AzureDevOpsGitBranchName>),
    Variables,
}

impl PortalAzureDevOpsPipelineView {
    pub(crate) const ALL: [Self; 5] = [
        Self::RunHistory,
        Self::Security,
        Self::Settings,
        Self::Yaml(None),
        Self::Variables,
    ];

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::RunHistory => "Run history",
            Self::Security => "Security",
            Self::Settings => "Settings",
            Self::Yaml(_) => "YAML",
            Self::Variables => "Variables",
        }
    }

    pub(crate) fn data_view(&self) -> &Self {
        match self {
            Self::Variables => &Self::Settings,
            view => view,
        }
    }

    pub(crate) fn icon(&self) -> ImageSource<'static> {
        match self {
            Self::RunHistory => navigation_icon(NavigationIcon::DEVOPS_PIPELINES),
            Self::Security => navigation_icon(NavigationIcon::ACCESS_CONTROL),
            Self::Settings => navigation_icon(NavigationIcon::DEVOPS_AGENT_POOLS),
            Self::Yaml(_) => navigation_icon(NavigationIcon::DEVOPS_REPOS),
            Self::Variables => navigation_icon(NavigationIcon::DEVOPS_SERVICE_CONNECTIONS),
        }
    }

    pub(crate) fn target(
        self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
    ) -> PortalTabTarget {
        PortalTabTarget::AzureDevOpsPipeline {
            organization: Box::new(organization.clone()),
            project,
            definition_id,
            view: self,
        }
    }

    pub(crate) fn cli_command(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        authentication: AzureDevOpsAuthenticationArgs,
    ) -> Result<Option<String>> {
        let organization = organization.clone();
        match self {
            Self::RunHistory => format_shell_command(
                "ct az devops build list".to_owned(),
                &AzureDevOpsBuildListArgs {
                    organization,
                    project: project.into(),
                    authentication,
                    no_cache: false,
                    definition: vec![definition_id],
                    status: None,
                    result: None,
                    branch: None,
                    limit: AzureDevOpsBuildListLimit::DEFAULT,
                },
            ),
            Self::Security => format_shell_command(
                "ct az devops build definition security".to_owned(),
                &AzureDevOpsBuildDefinitionSecurityArgs {
                    organization,
                    project,
                    authentication,
                    id: definition_id,
                    no_cache: false,
                },
            ),
            Self::Settings => format_shell_command(
                "ct az devops build definition show".to_owned(),
                &AzureDevOpsBuildDefinitionShowArgs {
                    id: definition_id,
                    organization,
                    project: project.into(),
                    authentication,
                    revision: None,
                    no_cache: false,
                },
            ),
            Self::Variables => format_shell_command(
                "ct az devops build definition variables".to_owned(),
                &AzureDevOpsBuildDefinitionVariablesArgs {
                    id: definition_id,
                    organization,
                    project: project.into(),
                    authentication,
                    no_cache: false,
                },
            ),
            Self::Yaml(branch) => format_shell_command(
                "ct az devops build definition yaml".to_owned(),
                &AzureDevOpsBuildDefinitionYamlArgs {
                    organization,
                    project: project.into(),
                    authentication,
                    id: definition_id,
                    branch: branch.clone(),
                    no_cache: false,
                },
            ),
        }
        .map(Some)
    }

    /// The pipeline overview URL contains the [definition ID](https://learn.microsoft.com/azure/devops/pipelines/tasks/reference/download-pipeline-artifact-v2#how-can-i-find-the-id-of-the-pipeline-i-want-to-download-an-artifact-from).
    pub(crate) fn portal_url(
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
    ) -> String {
        format!(
            "{}/{project}/_build?definitionId={definition_id}&_a=summary",
            organization.expanded_form().trim_end_matches('/'),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_yaml_address_keeps_the_pipeline_identity_and_branch() -> Result<()> {
        let organization = "team-example".parse()?;
        let project = "00000000-0000-0000-0000-000000000001".parse()?;
        let definition_id = "21".parse()?;
        let branch: AzureDevOpsGitBranchName = "refs/heads/release/example".parse()?;
        let view = PortalAzureDevOpsPipelineView::Yaml(Some(branch.clone()));
        let target = view.clone().target(&organization, project, definition_id);
        let restored: PortalTabTarget = facet_json::from_str(&facet_json::to_string(&target)?)?;
        assert_eq!(restored, target);
        let command = view
            .cli_command(
                &organization,
                project,
                definition_id,
                AzureDevOpsAuthenticationArgs::default(),
            )?
            .expect("pipeline YAML has a CLI address");
        let args: Vec<_> = command
            .strip_prefix("ct az devops build definition yaml ")
            .expect("the address starts with the YAML command")
            .split_whitespace()
            .map(|argument| argument.trim_matches('\''))
            .collect();
        let parsed = figue::from_slice::<AzureDevOpsBuildDefinitionYamlArgs>(&args)
            .into_result()
            .expect("the copied command should parse")
            .get();
        assert_eq!(parsed.id, definition_id);
        assert_eq!(parsed.organization, organization);
        assert!(command.contains("--organization"), "{command}");
        assert_eq!(parsed.project, project.into());
        assert_eq!(parsed.branch, Some(branch));
        Ok(())
    }
}
