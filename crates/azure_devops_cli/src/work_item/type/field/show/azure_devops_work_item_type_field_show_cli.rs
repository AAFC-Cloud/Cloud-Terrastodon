use crate::work_item::r#type::field::list::AzureDevOpsWorkItemTypeFieldListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldName;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeField;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeFieldGetRequest;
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
pub struct AzureDevOpsWorkItemTypeFieldShowArgs {
    #[facet(flatten)]
    pub args: AzureDevOpsWorkItemTypeFieldListArgs,
    /// Field reference name.
    #[facet(figue::positional)]
    pub field: AzureDevOpsWorkItemFieldName,
}

impl Operation for AzureDevOpsWorkItemTypeFieldShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsWorkItemTypeField;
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
            [action_subspace_ref::<AzureDevOpsWorkItemTypeFieldGetRequest<'static>,>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self
                .args
                .authentication
                .resolve(&self.args.organization, &executor)
                .await?;
            AzureDevOpsWorkItemTypeFieldGetRequest {
                org_url: Cow::Owned(self.args.organization),
                project: self.args.project,
                auth_selection,
                work_item_type: self.args.work_item_type,
                field: self.field,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemTypeFieldShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_type_field_show(
    args: &mut AzureDevOpsWorkItemTypeFieldShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.args
        .authentication
        .pin_authentication_scope(&args.args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemTypeFieldShowArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemTypeFieldShowArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemTypeFieldShowArgs,
    prepare_work_item_type_field_show
);
