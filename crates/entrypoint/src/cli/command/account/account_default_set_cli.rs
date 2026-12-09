use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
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

/// Set the default account for its registered tenant or service namespace.
#[derive(Debug, Clone, Facet)]
pub struct AccountDefaultSetArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}
impl AccountDefaultSetArgs {
    async fn set_default(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountId> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve(Some(&self.account), None)?;
        eyre::ensure!(
            !matches!(
                account.namespace,
                CloudTerrastodonAccountNamespace::BmcHelix { .. }
            ),
            "use `ct account default helix set <account> --server <name>` for a BMC Helix server"
        );
        store.set_default(account.id, cancellation).await?;
        Ok(account.id)
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.set_default(cancellation).await?))
    }
}

impl Operation for AccountDefaultSetArgs {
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

cloud_terrastodon_registry::register_thing!(AccountDefaultSetArgs);

cloud_terrastodon_registry::register_operation!(
    AccountDefaultSetArgs,
    cli {
        ask_by_default: true,
    },
);
