use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsTestSuite;
use cloud_terrastodon_azure_devops::AzureDevOpsTestSuiteListRequest;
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
use std::sync::Arc;

/// Show Azure DevOps test suite details.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsTestSuiteShowArgs {
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,

    /// Test plan id.
    #[facet(figue::named)]
    pub plan: String,

    /// Suite id or name.
    #[facet(figue::named)]
    pub suite: String,
}

impl Operation for AzureDevOpsTestSuiteShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureDevOpsTestSuite>;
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
            [action_subspace_ref::<
                AzureDevOpsTestSuiteListRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let suites = AzureDevOpsTestSuiteListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                plan: self.plan,
                auth_selection,
            }
            .execute(&executor)
            .await?;
            if let Some(suite) = suites
                .into_iter()
                .find(|s| s.name == self.suite || s.id.to_string() == self.suite)
            {
                Ok(suite)
            } else {
                bail!("No test suite found matching '{}'.", self.suite);
            }
        })
    }
}

impl AzureDevOpsTestSuiteShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_test_suite_show(
    args: &mut AzureDevOpsTestSuiteShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsTestSuiteShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsTestSuiteShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsTestSuiteShowArgs, prepare_test_suite_show);
