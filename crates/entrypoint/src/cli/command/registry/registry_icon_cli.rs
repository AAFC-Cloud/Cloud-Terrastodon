use super::RegistryIconListArgs;
use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Browse artwork available in this build.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryIconArgs {
    #[facet(figue::subcommand)]
    pub command: RegistryIconCommand,
}

#[derive(Debug, Clone, Arbitrary, Facet)]
#[repr(u8)]
pub enum RegistryIconCommand {
    /// List icon keys, names and categories for navigation and Excalidraw.
    List(RegistryIconListArgs),
}

impl RegistryIconArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            RegistryIconCommand::List(args) => args.invoke(scope),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RegistryIconArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryIconArgs);
cloud_terrastodon_registry::register_thing!(RegistryIconCommand);
cloud_terrastodon_registry::register_arbitrary!(RegistryIconCommand);
