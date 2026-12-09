use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountDefault;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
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

/// List explicitly configured account defaults across tenant and service namespaces.
#[derive(Debug, Clone, Facet)]
pub struct AccountDefaultListArgs {}

impl AccountDefaultListArgs {
    fn load_defaults(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<CloudTerrastodonAccountDefault>> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => store.load_for_account(scope.account_id())?,
            None => store.load()?,
        };
        Ok(catalogue.defaults)
    }

    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.load_defaults(executor)?))
    }
}

impl Operation for AccountDefaultListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<CloudTerrastodonAccountDefault>;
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
        Box::pin(async move { self.load_defaults(&executor) })
    }
}

cloud_terrastodon_registry::register_thing!(AccountDefaultListArgs);

cloud_terrastodon_registry::register_operation!(
    AccountDefaultListArgs,
    cli {
        ask_by_default: true,
    },
);
