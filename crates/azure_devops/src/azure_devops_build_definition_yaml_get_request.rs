use crate::AzureDevOpsBuildDefinitionGetRequest;
use crate::AzureDevOpsGitFileContentGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionYaml;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::OptionExt;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

/// Resolve the YAML path from [Build Definitions Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/get?view=azure-devops-rest-7.1)
/// and read it through [Git Items Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1).
/// The Azure DevOps Git API reads repositories in this organization. External
/// repository providers have their own identity and API and are not queried.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsBuildDefinitionYamlGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub definition_id: AzureDevOpsBuildDefinitionId,
    /// An explicit source branch overrides the definition's configured default.
    pub branch: Option<AzureDevOpsGitBranchName>,
    /// Refresh the definition and the discovered repository file.
    #[facet(default)]
    pub refresh: bool,
}

impl<'a> Arbitrary<'a> for AzureDevOpsBuildDefinitionYamlGetRequest<'static> {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(input.arbitrary()?),
            project: AzureDevOpsProjectArgument::arbitrary(input)?.into_owned(),
            auth_selection: input.arbitrary()?,
            definition_id: input.arbitrary()?,
            branch: input.arbitrary()?,
            refresh: input.arbitrary()?,
        })
    }
}

impl Operation for AzureDevOpsBuildDefinitionYamlGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = AzureDevOpsBuildDefinitionYaml;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [
                action_subspace_ref::<AzureDevOpsBuildDefinitionGetRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsGitFileContentGetRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error> {
        Ok(Some(OperationAuthentication {
            selection: self.auth_selection.into(),
            target: self.org_url.api_url("dev.azure.com", "_apis", &[])?,
        }))
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let definition = AzureDevOpsBuildDefinitionGetRequest {
                org_url: Cow::Borrowed(&self.org_url),
                project: self.project,
                auth_selection: self.auth_selection,
                definition_id: self.definition_id,
                revision: None,
            }
            .execute(&executor)
            .with_invalidation(self.refresh)
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            let path = definition
                .process
                .yaml_filename
                .as_ref()
                .ok_or_eyre("This build definition has no configured YAML file")?;
            let repo_id = definition.repository.azure_repos_id()?;
            let branch = match self.branch {
                Some(branch) => Some(branch),
                None => definition
                    .repository
                    .default_branch
                    .as_deref()
                    .map(str::parse)
                    .transpose()
                    .wrap_err("The pipeline's default branch is not a Git branch name")?,
            };
            let item = AzureDevOpsGitFileContentGetRequest {
                org_url: self.org_url,
                repo_id,
                auth_selection: self.auth_selection,
                path: path.as_str().parse()?,
                branch: branch.clone(),
            }
            .execute(&executor)
            .with_invalidation(self.refresh)
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            Ok(AzureDevOpsBuildDefinitionYaml {
                repository_id: repo_id,
                path: path.clone(),
                branch,
                content: item
                    .content
                    .clone()
                    .ok_or_eyre("Git Items did not return text for the pipeline YAML")?,
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionYamlGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionYamlGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionYamlGetRequest<'static>);
