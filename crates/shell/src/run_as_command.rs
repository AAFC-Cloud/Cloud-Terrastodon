use crate::ShellRunAs;
use facet::Facet;

/// Run a braced shell expression with agent permissions.
#[derive(Debug, Clone, Facet)]
pub struct RunAsCommand {
    #[facet(figue::positional)]
    pub identity: ShellRunAs,
    #[facet(figue::positional)]
    pub body: String,
}

cloud_terrastodon_registry::register_thing!(RunAsCommand);
// Resolving a local agent profile reads saved rules. Keep this out of rule evaluation itself.
cloud_terrastodon_registry::register_agent_command!(RunAsCommand, ask_by_default: false, effects = [Read]);
