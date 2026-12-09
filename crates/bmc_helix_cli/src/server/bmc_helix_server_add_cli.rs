use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServer;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerUrl;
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
pub struct BmcHelixServerAddArgs {
    /// Local name for this server.
    #[facet(figue::named)]
    pub name: BmcHelixServerName,
    /// Base HTTPS URL for the AR System and sign-in.
    #[facet(figue::named)]
    pub url: BmcHelixServerUrl,
    /// Innovation Suite HTTPS origin when it differs from the AR System origin.
    #[facet(figue::named)]
    pub innovation_suite_url: Option<BmcHelixServerUrl>,
}

impl BmcHelixServerAddArgs {
    fn add_server(self) -> Result<BmcHelixServer> {
        BmcHelixServerStore::configured().add(BmcHelixServer {
            name: self.name,
            url: self.url,
            innovation_suite_url: self.innovation_suite_url,
        })
    }

    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.add_server()?))
    }
}

impl Operation for BmcHelixServerAddArgs {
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.add_server() })
    }
}

cloud_terrastodon_registry::register_thing!(BmcHelixServerAddArgs);

cloud_terrastodon_registry::register_operation!(
    BmcHelixServerAddArgs,
    cli {
        ask_by_default: true,
    },
);
