use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_bmc_helix::BmcHelixServerCatalog;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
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

#[derive(Debug, Clone, Facet)]
pub struct BmcHelixServerListArgs {}

impl BmcHelixServerListArgs {
    fn load_catalog(self) -> Result<BmcHelixServerCatalog> {
        BmcHelixServerStore::configured().load()
    }

    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.load_catalog()?))
    }
}

impl Operation for BmcHelixServerListArgs {
    type Subspace = SingleActionSubspace;
    type Output = BmcHelixServerCatalog;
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

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.load_catalog() })
    }
}

cloud_terrastodon_registry::register_thing!(BmcHelixServerListArgs);

cloud_terrastodon_registry::register_operation!(
    BmcHelixServerListArgs,
    cli {
        ask_by_default: true,
    },
);
