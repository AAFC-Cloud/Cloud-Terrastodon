use facet::Facet;
#[derive(Clone, Facet)]
pub struct StreamPauseArgs {
    #[facet(figue::positional)]
    pub id: String,
}
cloud_terrastodon_registry::register_thing!(StreamPauseArgs);
cloud_terrastodon_registry::register_agent_command!(StreamPauseArgs, ask_by_default: true, effects = [Write]);
