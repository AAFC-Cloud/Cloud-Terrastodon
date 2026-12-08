use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProject;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::sync::Arc;

/// Azure DevOps project-related commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsProjectShowArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project id (UUID) or project name.
    #[facet(figue::positional, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,
}

impl CliCommand for AzureDevOpsProjectShowArgs {
    fn output_shape(&self) -> &'static Shape {
        Arc::<AzureDevOpsProject>::SHAPE
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[],
            vec![AzureDevOpsProjectsListRequest::plan()],
        ))
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
        Box::pin(async move {
            self.authentication
                .pin_authentication_scope(&self.org, executor)
                .await
                .map(Some)
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.org, executor).await?;
            let projects = AzureDevOpsProjectsListRequest {
                org_url: Cow::Borrowed(&self.org),
                auth_selection,
            }
            .execute(executor)
            .with_invalidation(self.no_cache)
            .await?;
            let project = projects
                .iter()
                .find(|project| self.project.matches(project))
                .ok_or_else(|| eyre!("No project found matching '{}'.", self.project))?;
            Ok(CliOutput::facet(Arc::clone(project)))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProjectShowArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureDevOpsProjectShowArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[AzureDevOpsProjectsListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        output_shape: None,
        read_only_usage: None,
    },
);
