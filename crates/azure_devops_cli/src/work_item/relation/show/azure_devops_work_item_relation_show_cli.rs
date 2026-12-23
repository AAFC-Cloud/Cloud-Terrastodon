use crate::work_item::relation::AzureDevOpsWorkItemRelationTarget;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelation;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationSelector;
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
pub struct AzureDevOpsWorkItemRelationShowArgs {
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
    /// Relation reference name, such as System.LinkTypes.Related.
    #[facet(figue::named, rename = "type")]
    pub relation_type: AzureDevOpsWorkItemRelationTypeName,
    /// Target work item ID or relation URL. The target is not fetched.
    #[facet(figue::named)]
    pub target: AzureDevOpsWorkItemRelationTarget,
}

impl Operation for AzureDevOpsWorkItemRelationShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsWorkItemRelation;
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
            let target = self
                .target
                .into_relation_url(&self.organization)
                .into_work_item()?;
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let item = AzureDevOpsWorkItemGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: Some(self.project),
                auth_selection,
                id: self.id,
                expand: Default::default(),
                fields: Vec::new(),
                as_of: None,
            }
            .execute(&executor)
            .await?;
            let index = AzureDevOpsWorkItemRelationSelector {
                rel: self.relation_type,
                target,
            }
            .index(&self.organization, &item)?;
            let relation = &item
                .relations
                .as_ref()
                .ok_or_else(|| eyre::eyre!("No relations returned"))?[index];
            Ok(relation.clone())
        })
    }
}

impl AzureDevOpsWorkItemRelationShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_relation_show(
    args: &mut AzureDevOpsWorkItemRelationShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRelationShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemRelationShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemRelationShowArgs,
    prepare_work_item_relation_show
);
