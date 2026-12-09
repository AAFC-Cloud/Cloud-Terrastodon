use crate::work_item::relation::show::AzureDevOpsWorkItemRelationShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationChange;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationChangeRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationSelector;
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
pub struct AzureDevOpsWorkItemRelationRemoveArgs {
    #[facet(flatten)]
    pub relation: AzureDevOpsWorkItemRelationShowArgs,
    /// Ask the server to validate without saving changes.
    #[facet(figue::named, default)]
    pub validate_only: bool,
    /// Do not fire any notifications for this change.
    #[facet(figue::named, default)]
    pub suppress_notifications: bool,
    /// Require this revision before changing the work item.
    #[facet(figue::named)]
    pub if_rev: Option<i32>,
}

impl Operation for AzureDevOpsWorkItemRelationRemoveArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzureDevOpsWorkItemRelationChangeRequest<'static> as ExecutableRequest>::Output;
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
            [action_subspace_ref::<AzureDevOpsWorkItemRelationChangeRequest<'static>,>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let target = self
                .relation
                .target
                .into_relation_url(&self.relation.organization)
                .into_work_item()?;
            let auth_selection = self
                .relation
                .authentication
                .resolve(&self.relation.organization, &executor)
                .await?;
            let change =
                AzureDevOpsWorkItemRelationChange::Remove(AzureDevOpsWorkItemRelationSelector {
                    rel: self.relation.relation_type,
                    target,
                });
            AzureDevOpsWorkItemRelationChangeRequest {
                org_url: Cow::Owned(self.relation.organization),
                project: Some(self.relation.project),
                auth_selection,
                id: self.relation.id,
                change,
                validate_only: self.validate_only,
                suppress_notifications: self.suppress_notifications,
                if_rev: self.if_rev,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemRelationRemoveArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_relation_remove(
    args: &mut AzureDevOpsWorkItemRelationRemoveArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.relation
        .authentication
        .pin_authentication_scope(&args.relation.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRelationRemoveArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemRelationRemoveArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemRelationRemoveArgs,
    prepare_work_item_relation_remove
);
