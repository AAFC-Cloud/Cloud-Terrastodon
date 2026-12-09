use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemForm;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemType;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeFormGetRequest;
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

/// Show the process form layout and field constraints for a work item type.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemTypeFormArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item type name or reference name.
    #[facet(figue::positional)]
    pub name: AzureDevOpsWorkItemType,
    /// Refresh the project's cached form metadata.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsWorkItemTypeFormArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsWorkItemForm;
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
            [action_subspace_ref::<AzureDevOpsWorkItemTypeFormGetRequest<'static>,>(SingleActionSubspace::Default)],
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
            AzureDevOpsWorkItemTypeFormGetRequest {
                org_url: Cow::Owned(self.organization),
                project: self.project,
                auth_selection,
                name: self.name,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsWorkItemTypeFormArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_type_form(
    args: &mut AzureDevOpsWorkItemTypeFormArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemTypeFormArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemTypeFormArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemTypeFormArgs,
    prepare_work_item_type_form
);
