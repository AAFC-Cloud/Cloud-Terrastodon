use facet::Facet;
#[derive(Clone, Facet)]
pub struct StreamResumeArgs {
    #[facet(figue::positional)]
    pub id: String,
}
cloud_terrastodon_registry::register_thing!(StreamResumeArgs);
cloud_terrastodon_registry::register_agent_command!(StreamResumeArgs, ask_by_default: true, effects = [Write]);
