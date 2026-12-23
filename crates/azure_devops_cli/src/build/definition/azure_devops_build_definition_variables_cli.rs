use super::AzureDevOpsPipelineVariable;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::EntraDirectoryObjectsByIdsRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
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
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use tracing::warn;

/// List a pipeline's variables and resolve public values that match Entra object IDs.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionVariablesArgs {
    /// Build definition ID.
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
    /// Refresh the definition and matching directory objects.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsBuildDefinitionVariablesArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsPipelineVariable>;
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
            [
                action_subspace_ref::<AzureDevOpsBuildDefinitionGetRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraDirectoryObjectsByIdsRequest>(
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
            let definition = AzureDevOpsBuildDefinitionGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                definition_id: self.id,
                revision: None,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            let ids = AzureDevOpsPipelineVariable::directory_ids(&definition);
            let objects = if ids.is_empty() {
                None
            } else {
                let lookup = async {
                    let authentication = match auth_selection {
                        AzureDevOpsAuthSelection::Bearer(selection) => selection,
                        AzureDevOpsAuthSelection::PersonalAccessToken { .. } => {
                            let org = TrackedAzureDevOpsOrganizationStore::configured()
                                .show(&self.organization)
                                .await?;
                            let Some(tenant_id) = org.and_then(|org| org.tenant_id) else {
                                return Ok(None);
                            };
                            executor.resolve_azure_authentication(
                                tenant_id,
                                None,
                                AuthSource::Auto,
                            )?
                        }
                    };
                    let objects = EntraDirectoryObjectsByIdsRequest {
                        ids,
                        authentication,
                    }
                    .execute(&executor)
                    .with_invalidation(self.no_cache)
                    .await?;
                    eyre::Ok(Some(
                        objects
                            .into_iter()
                            .map(|object| (*object.id().as_ref(), object))
                            .collect(),
                    ))
                }
                .await;
                executor.cancellation().bail_if_cancelled()?;
                match lookup {
                    Ok(objects) => objects,
                    Err(error) => {
                        warn!(%error, "Could not resolve Entra IDs in pipeline variables");
                        None
                    }
                }
            };
            Ok(AzureDevOpsPipelineVariable::list(
                &definition,
                objects.as_ref(),
            ))
        })
    }
}

impl AzureDevOpsBuildDefinitionVariablesArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_build_definition_variables(
    args: &mut AzureDevOpsBuildDefinitionVariablesArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionVariablesArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionVariablesArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionVariablesArgs,
    prepare_build_definition_variables
);
