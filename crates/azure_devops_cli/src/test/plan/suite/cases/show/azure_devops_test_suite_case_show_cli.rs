use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsTestSuiteCasesListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::SuiteTestCase;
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

/// Show Azure DevOps test case details.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsTestSuiteCaseShowArgs {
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

    /// Suite id.
    #[facet(figue::named)]
    pub suite: String,

    /// Test case id or name.
    #[facet(figue::named)]
    pub case: String,
}

impl Operation for AzureDevOpsTestSuiteCaseShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = SuiteTestCase;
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
                AzureDevOpsTestSuiteCasesListRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let case_id = self.case.parse::<AzureDevOpsWorkItemId>().ok();
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let cases = AzureDevOpsTestSuiteCasesListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                plan: self.plan,
                suite: self.suite,
                auth_selection,
            }
            .execute(&executor)
            .await?;
            if let Some(case) = cases.iter().find(|c| {
                c.test_case
                    .name
                    .as_ref()
                    .map(|n| n == &self.case)
                    .unwrap_or(false)
                    || case_id.is_some_and(|id| c.test_case.id == Some(id))
            }) {
                Ok(case.clone())
            } else {
                bail!("No test case found matching '{}'.", self.case);
            }
        })
    }
}

impl AzureDevOpsTestSuiteCaseShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_test_suite_case_show(
    args: &mut AzureDevOpsTestSuiteCaseShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsTestSuiteCaseShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsTestSuiteCaseShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsTestSuiteCaseShowArgs,
    prepare_test_suite_case_show
);
