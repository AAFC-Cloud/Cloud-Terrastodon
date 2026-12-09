use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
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

/// Set a tracked BMC Helix server's default account.
#[derive(Debug, Clone, Facet)]
pub struct AccountDefaultHelixSetArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Tracked Helix server name.
    #[facet(figue::named)]
    pub server: BmcHelixServerName,
}

impl AccountDefaultHelixSetArgs {
    async fn set_default(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountId> {
        let server = BmcHelixServerStore::configured().get(Some(&self.server))?;
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store
            .resolve_bmc_helix(&server.url, Some(&self.account))?
            .id;
        store
            .set_bmc_helix_default(&server.url, account_id, cancellation)
            .await?;
        Ok(account_id)
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.set_default(cancellation).await?))
    }
}

impl Operation for AccountDefaultHelixSetArgs {
    type Subspace = SingleActionSubspace;
    type Output = CloudTerrastodonAccountId;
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
        Box::pin(async move { self.set_default(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountDefaultHelixSetArgs);

cloud_terrastodon_registry::register_operation!(
    AccountDefaultHelixSetArgs,
    cli {
        ask_by_default: true,
    },
);
