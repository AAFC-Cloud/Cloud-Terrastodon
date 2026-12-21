use facet::Facet;
/// Schedule this pipeline in the background of its session.
#[derive(Clone, Facet)]
pub struct BackgroundCommand {}
cloud_terrastodon_registry::register_thing!(BackgroundCommand);
cloud_terrastodon_registry::register_agent_command!(BackgroundCommand, effects = []);
