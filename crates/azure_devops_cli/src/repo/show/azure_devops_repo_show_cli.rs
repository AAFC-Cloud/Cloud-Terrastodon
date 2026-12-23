use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsRepo;
use cloud_terrastodon_azure_devops::AzureDevOpsRepositoriesListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

/// Show Azure DevOps repo details.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsRepoShowArgs {
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,

    /// Repository id (UUID) or repository name.
    #[facet(figue::named)]
    pub repo: String,
}

impl Operation for AzureDevOpsRepoShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsRepo;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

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
                action_subspace_ref::<AzureDevOpsProjectsListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsRepositoriesListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            // Find a project matching the provided identifier (id or name).
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let projects = AzureDevOpsProjectsListRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
            }
            .execute(&executor)
            .await?;
            let maybe = projects.iter().find(|p| self.project.matches(p));

            if let Some(project) = maybe {
                let repos = AzureDevOpsRepositoriesListRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    project_id: project.id,
                    auth_selection,
                }
                .execute(&executor)
                .await?;
                if let Some(repo) = repos
                    .iter()
                    .find(|r| r.name == self.repo || r.id.to_string() == self.repo)
                {
                    Ok(repo.clone())
                } else {
                    bail!(
                        "No repository found matching '{}' in project {}.",
                        self.repo,
                        project.name
                    );
                }
            } else {
                bail!("No project found matching '{}'.", self.project);
            }
        })
    }
}

impl AzureDevOpsRepoShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_repo_show(
    args: &mut AzureDevOpsRepoShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsRepoShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsRepoShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsRepoShowArgs, prepare_repo_show);
