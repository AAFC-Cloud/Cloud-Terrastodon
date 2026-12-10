use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::resolve_local_account_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure::AzureTenantArgument;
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

/// Show the account profile and its registered sign-in mechanisms.
#[derive(Debug, Clone, Facet)]
pub struct AccountShowArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,

    /// Optional Azure tenant ID or tracked alias to disambiguate shared Entra account aliases.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,
}

impl AccountShowArgs {
    async fn show_account(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonAccountProfile> {
        resolve_local_account_filter(&self.account, self.tenant.as_ref(), executor).await
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.show_account(executor).await?))
    }
}

impl Operation for AccountShowArgs {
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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.show_account(&executor).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountShowArgs);

cloud_terrastodon_registry::register_operation!(
    AccountShowArgs,
    cli {
        ask_by_default: true,
    },
);
