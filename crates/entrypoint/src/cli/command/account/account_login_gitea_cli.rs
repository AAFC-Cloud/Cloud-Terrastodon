use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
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

/// Provision a Gitea account from its registered tea configuration.
#[derive(Debug, Clone, Facet)]
pub struct AccountLoginGiteaArgs {
    /// Account UUID or alias among Gitea accounts.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl AccountLoginGiteaArgs {
    async fn login_account(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountProfile> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve_in_namespaces(
            &self.account,
            |namespace| matches!(namespace, CloudTerrastodonAccountNamespace::Gitea { .. }),
            " among Gitea accounts",
        )?;
        store
            .login(
                account.id,
                Some(CloudTerrastodonCredentialSource::Gitea),
                None,
                cancellation,
            )
            .await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.login_account(cancellation).await?))
    }
}

impl Operation for AccountLoginGiteaArgs {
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
        Box::pin(async move { self.login_account(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountLoginGiteaArgs);

cloud_terrastodon_registry::register_operation!(
    AccountLoginGiteaArgs,
    cli {
        ask_by_default: true,
    },
);
