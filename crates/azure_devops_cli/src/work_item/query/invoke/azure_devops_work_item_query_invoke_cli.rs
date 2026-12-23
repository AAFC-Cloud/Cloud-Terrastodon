use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemQueryInvokeRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemQuerySelector;
use cloud_terrastodon_azure_devops::WorkItemQueryResult;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemQueryInvokeArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Saved query UUID. Supply either this or --wiql.
    #[facet(figue::positional)]
    pub id: Option<String>,
    /// WIQL text, or @file containing WIQL.
    #[facet(figue::named)]
    pub wiql: Option<String>,
}

impl Operation for AzureDevOpsWorkItemQueryInvokeArgs {
    type Subspace = SingleActionSubspace;
    type Output = WorkItemQueryResult;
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
            &[Effect::Read],
            [action_subspace_ref::<
                AzureDevOpsWorkItemQueryInvokeRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let query = match (self.id, self.wiql) {
                (Some(id), None) => AzureDevOpsWorkItemQuerySelector::Id(id.parse()?),
                (None, Some(wiql)) => AzureDevOpsWorkItemQuerySelector::Wiql(
                    cloud_terrastodon_rest::read_optional_body(Some(wiql))
                        .await?
                        .ok_or_else(|| eyre::eyre!("Missing text input"))?,
                ),
                _ => {
                    bail!("Specify exactly one saved query ID or --wiql");
                }
            };
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsWorkItemQueryInvokeRequest {
                org_url: Cow::Owned(self.organization),
                project: Some(self.project),
                auth_selection,
                query,
                top: None,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemQueryInvokeArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_query_invoke(
    args: &mut AzureDevOpsWorkItemQueryInvokeArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemQueryInvokeArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemQueryInvokeArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemQueryInvokeArgs,
    prepare_work_item_query_invoke
);
