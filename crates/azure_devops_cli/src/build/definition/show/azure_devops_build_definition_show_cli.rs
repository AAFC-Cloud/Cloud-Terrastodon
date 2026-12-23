use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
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
use std::sync::Arc;

/// Show a pipeline's full definition, including repository and YAML process details.
///
/// See Microsoft's [Definitions Get 7.1 API](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/get?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionShowArgs {
    /// Build definition ID from `build definition list`.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildDefinitionId,
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Retrieve a specific definition revision. Defaults to the latest revision.
    #[facet(figue::named)]
    pub revision: Option<i32>,
    /// Refresh cached results for this definition before fetching it.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsBuildDefinitionShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureDevOpsBuildDefinition>;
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
                AzureDevOpsBuildDefinitionGetRequest<'static>,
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
            AzureDevOpsBuildDefinitionGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: (self.project),
                auth_selection,
                definition_id: (self.id),
                revision: (self.revision),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsBuildDefinitionShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_build_definition_show(
    args: &mut AzureDevOpsBuildDefinitionShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionShowArgs,
    prepare_build_definition_show
);
