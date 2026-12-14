use facet::Facet;
/// Subscribe to items arriving after this stage starts.
#[derive(Clone, Facet)]
pub struct NewCommand {}
cloud_terrastodon_registry::register_thing!(NewCommand);
cloud_terrastodon_registry::register_agent_command!(NewCommand, ask_by_default: false, effects = []);
