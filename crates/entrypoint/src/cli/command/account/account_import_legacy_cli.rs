use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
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
/// Explicitly import an existing CT tenant login, browser credential, or legacy PAT.
/// This does not import an ambient Azure CLI login.
#[derive(Debug, Clone, Facet)]
pub struct AccountImportLegacyArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Credential mechanism to provision; omission uses the account preference.
    #[facet(figue::named)]
    pub source: Option<CloudTerrastodonCredentialSource>,
}
impl AccountImportLegacyArgs {
    async fn import_legacy(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountProfile> {
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store.load()?.resolve(Some(&self.account), None)?.id;
        store
            .import_legacy(account_id, self.source, cancellation)
            .await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.import_legacy(cancellation).await?))
    }
}

impl Operation for AccountImportLegacyArgs {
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
        Box::pin(async move { self.import_legacy(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountImportLegacyArgs);

cloud_terrastodon_registry::register_operation!(
    AccountImportLegacyArgs,
    cli {
        ask_by_default: true,
    },
);
