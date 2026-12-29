use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasIcon;
use eyre::Result;
use facet::Facet;

/// List the SVG and PNG icons available to the Excalidraw picker.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryIconListArgs {}

impl RegistryIconListArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        let icons = CanvasIcon::search("")?;
        scope.bail_if_cancelled()?;
        Ok(CliOutput::facet(icons))
    }
}

cloud_terrastodon_registry::register_thing!(RegistryIconListArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryIconListArgs);
