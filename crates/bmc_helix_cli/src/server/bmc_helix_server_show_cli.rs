use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServer;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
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
pub struct BmcHelixServerShowArgs {
    /// Tracked server name. Omit to show the configured default.
    #[facet(figue::positional)]
    pub name: Option<BmcHelixServerName>,
}

impl BmcHelixServerShowArgs {
    fn show_server(self) -> Result<BmcHelixServer> {
        BmcHelixServerStore::configured().get(self.name.as_ref())
    }

    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.show_server()?))
    }
}

impl Operation for BmcHelixServerShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = BmcHelixServer;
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
        Box::pin(async move { self.show_server() })
    }
}

cloud_terrastodon_registry::register_thing!(BmcHelixServerShowArgs);

cloud_terrastodon_registry::register_operation!(
    BmcHelixServerShowArgs,
    cli {
        ask_by_default: true,
    },
);
