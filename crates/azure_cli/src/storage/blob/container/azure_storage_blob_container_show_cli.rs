use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainer;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerGetRequest;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerId;
use cloud_terrastodon_azure::AzureStorageAccountBlobContainerName;
use cloud_terrastodon_azure::AzureStorageAccountId;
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
use std::borrow::Cow;
use std::sync::Arc;

/// Show one blob container's management-plane properties.
#[derive(Debug, Clone, Facet)]
pub struct AzureStorageBlobContainerShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Full ARM resource ID of the storage account.
    #[facet(figue::named, proxy = String)]
    pub storage_account: AzureStorageAccountId,
    /// Exact container name, including special names such as $web or $root.
    #[facet(figue::named, proxy = String)]
    pub container: AzureStorageAccountBlobContainerName,
    /// Refresh the selected container's cached properties.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureStorageBlobContainerShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureStorageAccountBlobContainer>;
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
                AzureStorageAccountBlobContainerGetRequest<'static>,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            AzureStorageAccountBlobContainerGetRequest {
                authentication: self.authentication.resolve(&executor).await?,
                container_id: Cow::Owned(AzureStorageAccountBlobContainerId {
                    storage_account_id: self.storage_account,
                    container_name: self.container,
                }),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureStorageBlobContainerShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_storage_blob_container_show(
    args: &mut AzureStorageBlobContainerShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureStorageBlobContainerShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureStorageBlobContainerShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureStorageBlobContainerShowArgs,
    prepare_storage_blob_container_show
);
