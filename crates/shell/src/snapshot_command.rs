use facet::Facet;
/// Read the items currently present without waiting for completion.
#[derive(Clone, Facet)]
pub struct SnapshotCommand {}
cloud_terrastodon_registry::register_thing!(SnapshotCommand);
cloud_terrastodon_registry::register_agent_command!(SnapshotCommand, ask_by_default: false, effects = []);
