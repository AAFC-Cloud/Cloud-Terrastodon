use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldDefinitionGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldName;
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
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemFieldDefinitionShowArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Resource name or reference name.
    #[facet(figue::positional)]
    pub name: AzureDevOpsWorkItemFieldName,
}

impl Operation for AzureDevOpsWorkItemFieldDefinitionShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsWorkItemFieldDefinition;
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
                AzureDevOpsWorkItemFieldDefinitionGetRequest<'static>,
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
            AzureDevOpsWorkItemFieldDefinitionGetRequest {
                org_url: Cow::Owned(self.organization),
                auth_selection,
                name: self.name,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemFieldDefinitionShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_field_definition_show(
    args: &mut AzureDevOpsWorkItemFieldDefinitionShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFieldDefinitionShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemFieldDefinitionShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemFieldDefinitionShowArgs,
    prepare_work_item_field_definition_show
);
