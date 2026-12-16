use facet::Facet;
/// Withhold the pipeline value from the model.
#[derive(Clone, Facet)]
pub struct HideCommand {}
cloud_terrastodon_registry::register_thing!(HideCommand);
cloud_terrastodon_registry::register_agent_command!(HideCommand, ask_by_default: false, effects = []);
