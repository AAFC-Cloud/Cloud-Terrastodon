use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountListEntry;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List registered account identities and their preferred sign-in sources.
#[derive(Debug, Clone, Facet)]
pub struct AccountListArgs {}

impl AccountListArgs {
    pub fn static_source_shape(&self) -> &'static Shape {
        <Vec<CloudTerrastodonAccountListEntry>>::SHAPE
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            self.execute(executor).invoke_approved_root().await?,
        ))
    }
}

impl Operation for AccountListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<CloudTerrastodonAccountListEntry>;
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
        Box::pin(async move {
            let store = CloudTerrastodonAccountStore::configured();
            let catalogue = match executor.account_scope() {
                Some(scope) => store.load_for_account(scope.account_id())?,
                None => store.load()?,
            };
            Ok(catalogue
                .accounts
                .into_iter()
                .map(CloudTerrastodonAccountListEntry::from)
                .collect::<Vec<_>>())
        })
    }
}

cloud_terrastodon_registry::register_thing!(AccountListArgs);

cloud_terrastodon_registry::register_operation!(
    AccountListArgs,
    cli {
        ask_by_default: true,
    },
);
