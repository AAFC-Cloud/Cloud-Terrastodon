use super::RegistryOperationListArgs;
use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Inspect operation contracts and shell command capabilities.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryOperationArgs {
    #[facet(figue::subcommand)]
    pub command: RegistryOperationCommand,
}

#[derive(Debug, Clone, Arbitrary, Facet)]
#[repr(u8)]
pub enum RegistryOperationCommand {
    /// List operation requests, results, declared effects and subspaces.
    List(RegistryOperationListArgs),
}

impl RegistryOperationArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            RegistryOperationCommand::List(args) => args.invoke(scope),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RegistryOperationArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryOperationArgs);
cloud_terrastodon_registry::register_thing!(RegistryOperationCommand);
cloud_terrastodon_registry::register_arbitrary!(RegistryOperationCommand);
