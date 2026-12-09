use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemType;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeField;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeFieldListRequest;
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
pub struct AzureDevOpsWorkItemTypeFieldListArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item type name.
    #[facet(figue::named, rename = "type")]
    pub work_item_type: AzureDevOpsWorkItemType,
}

impl Operation for AzureDevOpsWorkItemTypeFieldListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsWorkItemTypeField>;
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
            [action_subspace_ref::<AzureDevOpsWorkItemTypeFieldListRequest<'static>,>(SingleActionSubspace::Default)],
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
            AzureDevOpsWorkItemTypeFieldListRequest {
                org_url: Cow::Owned(self.organization),
                project: self.project,
                auth_selection,
                work_item_type: self.work_item_type,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemTypeFieldListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_type_field_list(
    args: &mut AzureDevOpsWorkItemTypeFieldListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemTypeFieldListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemTypeFieldListArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemTypeFieldListArgs,
    prepare_work_item_type_field_list
);
