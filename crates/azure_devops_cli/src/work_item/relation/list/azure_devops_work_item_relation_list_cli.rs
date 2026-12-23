use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelation;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationTypeName;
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
pub struct AzureDevOpsWorkItemRelationListArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item ID.
    #[facet(figue::positional)]
    pub id: AzureDevOpsWorkItemId,
    /// Optional relation reference name filter.
    #[facet(figue::named, rename = "type")]
    pub relation_type: Option<AzureDevOpsWorkItemRelationTypeName>,
}

impl Operation for AzureDevOpsWorkItemRelationListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsWorkItemRelation>;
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
                action_subspace_ref::<AzureDevOpsWorkItemGetRequest<'static>>(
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
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let relations = AzureDevOpsWorkItemGetRequest {
                org_url: Cow::Owned(self.organization),
                project: Some(self.project),
                auth_selection,
                id: self.id,
                expand: Default::default(),
                fields: Vec::new(),
                as_of: None,
            }
            .execute(&executor)
            .await?
            .relations
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                self.relation_type
                    .as_ref()
                    .is_none_or(|kind| &r.rel == kind)
            })
            .collect();
            Ok(relations)
        })
    }
}

impl AzureDevOpsWorkItemRelationListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_relation_list(
    args: &mut AzureDevOpsWorkItemRelationListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRelationListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemRelationListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemRelationListArgs,
    prepare_work_item_relation_list
);
