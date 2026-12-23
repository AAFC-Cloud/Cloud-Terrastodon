use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureStorageAccount;
use cloud_terrastodon_azure::AzureStorageAccountGetRequest;
use cloud_terrastodon_azure::AzureStorageAccountId;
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

/// Show one storage account's typed properties directly through Azure Resource Manager.
#[derive(Debug, Clone, Facet)]
pub struct AzureStorageAccountShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Full ARM resource ID of the storage account.
    #[facet(figue::named, proxy = String)]
    pub storage_account: AzureStorageAccountId,
    /// Refresh only this storage account's cached properties.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureStorageAccountShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureStorageAccount>;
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
                action_subspace_ref::<AzureStorageAccountGetRequest<'static>>(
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
            AzureStorageAccountGetRequest {
                authentication: self.authentication.resolve(&executor).await?,
                storage_account_id: Cow::Borrowed(&self.storage_account),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureStorageAccountShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(Self::output(self.execute(executor).await?))
    }

    /// Preserve the show command's presentation when previewing an already-loaded account.
    pub fn output(account: Arc<AzureStorageAccount>) -> CliOutput {
        CliOutput::facet(account)
    }
}

async fn prepare_storage_account_show(
    args: &mut AzureStorageAccountShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureStorageAccountShowArgs);
cloud_terrastodon_registry::register_operation!(AzureStorageAccountShowArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureStorageAccountShowArgs,
    prepare_storage_account_show
);
