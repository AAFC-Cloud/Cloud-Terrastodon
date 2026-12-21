use super::RegistryTypeListArgs;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_shell::RegistryTypeShowArgs;
use eyre::Result;
use facet::Facet;

/// Inspect linked Facet definitions without invoking a command.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct RegistryTypeArgs {
    #[facet(figue::subcommand)]
    pub command: RegistryTypeCommand,
}

#[derive(Debug, Clone, Arbitrary, Facet)]
#[repr(u8)]
pub enum RegistryTypeCommand {
    /// List all reachable types, including nested fields and enum payloads.
    List(RegistryTypeListArgs),
    /// Show fields, variants and references for one type.
    Show(#[arbitrary(with = arbitrary_type)] RegistryTypeShowArgs),
}

fn arbitrary_type(input: &mut Unstructured<'_>) -> arbitrary::Result<RegistryTypeShowArgs> {
    Ok(RegistryTypeShowArgs {
        name: *input.choose(RegisteredShape::linked())?,
    })
}

impl RegistryTypeArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            RegistryTypeCommand::List(args) => args.invoke(scope),
            RegistryTypeCommand::Show(args) => args.invoke(),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RegistryTypeArgs);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeArgs);
cloud_terrastodon_registry::register_thing!(RegistryTypeCommand);
cloud_terrastodon_registry::register_arbitrary!(RegistryTypeCommand);
