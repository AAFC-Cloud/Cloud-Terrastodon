use super::RegistryIconArgs;
use super::RegistryOperationArgs;
use super::RegistryTypeArgs;
use super::entry::RegistryEntryArgs;
use arbitrary::Arbitrary;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Inspect linked types, Things, operations, functions and icons.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryArgs {
    #[facet(figue::subcommand)]
    pub command: RegistryCommand,
}

/// Registry metadata inspection commands.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[repr(u8)]
pub enum RegistryCommand {
    /// Inspect registered operations and their declared effects.
    Entry(RegistryEntryArgs),
    /// Browse the Facet types linked into this executable.
    Type(RegistryTypeArgs),
    /// Inspect operation contracts and command capabilities.
    Operation(RegistryOperationArgs),
    /// Browse icons available in this build.
    Icon(RegistryIconArgs),
}

impl RegistryArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        self.command.invoke(cancellation).await
    }
}

impl RegistryCommand {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        match self {
            Self::Entry(args) => Box::pin(args.invoke(cancellation)).await,
            Self::Type(args) => args.invoke(cancellation),
            Self::Operation(args) => args.invoke(cancellation),
            Self::Icon(args) => args.invoke(cancellation),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RegistryArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryArgs);
cloud_terrastodon_registry::register_thing!(RegistryCommand);
cloud_terrastodon_registry::register_arbitrary!(RegistryCommand);
