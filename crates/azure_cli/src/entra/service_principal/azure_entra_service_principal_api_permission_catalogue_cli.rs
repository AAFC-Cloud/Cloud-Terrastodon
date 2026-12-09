use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraServicePrincipalApiPermissionCatalogue;
use cloud_terrastodon_azure::EntraServicePrincipalApiPermissionCatalogueGetRequest;
use cloud_terrastodon_azure::EntraServicePrincipalLookupId;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

/// Show the roles and delegated permission scopes exposed by an Entra service principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraServicePrincipalApiPermissionCatalogueArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Resource service principal object ID.
    #[facet(figue::named, proxy = String)]
    pub service_principal_id: EntraServicePrincipalObjectId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureEntraServicePrincipalApiPermissionCatalogueArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<EntraServicePrincipalApiPermissionCatalogue>;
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
            [legacy_request_subspace_ref::<
                EntraServicePrincipalApiPermissionCatalogueGetRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            EntraServicePrincipalApiPermissionCatalogueGetRequest {
                authentication: self.authentication.resolve(&executor).await?,
                lookup: EntraServicePrincipalLookupId::ObjectId(self.service_principal_id),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureEntraServicePrincipalApiPermissionCatalogueArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_service_principal_api_permission_catalogue(
    args: &mut AzureEntraServicePrincipalApiPermissionCatalogueArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraServicePrincipalApiPermissionCatalogueArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraServicePrincipalApiPermissionCatalogueArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraServicePrincipalApiPermissionCatalogueArgs,
    prepare_entra_service_principal_api_permission_catalogue
);
