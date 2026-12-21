use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_registry::RegistryCatalogue;
use eyre::Result;
use facet::Facet;

/// List reflected types, registration sites and counts of incoming references.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryTypeListArgs {
    /// Include only Things with value registrations, including automatic collection forms.
    #[facet(figue::named, default)]
    pub things_only: bool,
}

impl RegistryTypeListArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        let catalogue = RegistryCatalogue::linked()?;
        scope.bail_if_cancelled()?;
        Ok(CliOutput::facet(if self.things_only {
            catalogue.things.clone()
        } else {
            catalogue.types.clone()
        }))
    }
}

cloud_terrastodon_registry::register_thing!(RegistryTypeListArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeListArgs);
