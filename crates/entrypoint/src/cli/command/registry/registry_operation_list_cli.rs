use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_registry::RegistryCatalogue;
use eyre::Result;
use facet::Facet;

/// Inspect registered operation contracts and shell command capabilities.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryOperationListArgs {}

impl RegistryOperationListArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        let catalogue = RegistryCatalogue::linked()?;
        scope.bail_if_cancelled()?;
        Ok(CliOutput::facet(catalogue.operations.clone()))
    }
}

cloud_terrastodon_registry::register_thing!(RegistryOperationListArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryOperationListArgs);
