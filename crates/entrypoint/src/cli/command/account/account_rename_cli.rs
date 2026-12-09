use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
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

/// Change a registered account's alias.
#[derive(Debug, Clone, Facet)]
pub struct AccountRenameArgs {
    /// Account UUID or unambiguous alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,

    /// New alias, unique within the account's tenant or service.
    #[facet(figue::positional, proxy = String)]
    pub new_name: CloudTerrastodonAccountAlias,
}

impl AccountRenameArgs {
    async fn rename_account(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountProfile> {
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store.load()?.resolve(Some(&self.account), None)?.id;
        store.rename(account_id, self.new_name, cancellation).await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.rename_account(cancellation).await?))
    }
}

impl Operation for AccountRenameArgs {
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
        Box::pin(async move { self.rename_account(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountRenameArgs);

cloud_terrastodon_registry::register_operation!(
    AccountRenameArgs,
    cli {
        ask_by_default: true,
    },
);
