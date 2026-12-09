use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Register browser authentication for an existing account. Login verifies
/// that the selected user matches its established tenant-local identity.
#[derive(Debug, Clone, Facet)]
pub struct AccountCredentialAddBrowserArgs {
    /// Account UUID or alias in the selected tenant.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    #[facet(figue::named)]
    pub tenant: AzureTenantArgument<'static>,
    #[facet(figue::named, proxy = String)]
    pub client_id: EntraApplicationClientId,
}
impl AccountCredentialAddBrowserArgs {
    async fn register_credential(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountProfile> {
        let store = CloudTerrastodonAccountStore::configured();
        let tenant_id = self.tenant.resolve(cancellation).await?;
        let account_id = store
            .load()?
            .resolve(
                Some(&self.account),
                Some(&CloudTerrastodonAccountNamespace::Entra { tenant_id }),
            )?
            .id;
        store
            .register_credential(
                account_id,
                CloudTerrastodonAccountCredential::Browser {
                    tenant_id,
                    client_id: self.client_id,
                },
                cancellation,
            )
            .await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            self.register_credential(cancellation).await?,
        ))
    }
}

impl Operation for AccountCredentialAddBrowserArgs {
    type Subspace = SingleActionSubspace;
    type Output = CloudTerrastodonAccountProfile;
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.register_credential(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountCredentialAddBrowserArgs);

cloud_terrastodon_registry::register_operation!(
    AccountCredentialAddBrowserArgs,
    cli {
        ask_by_default: true,
    },
);
