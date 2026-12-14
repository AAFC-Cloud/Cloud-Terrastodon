use facet::Facet;

#[derive(Clone, Facet)]
pub struct JobShowCommand {
    /// Job ID from `job list`.
    #[facet(figue::positional)]
    pub id: String,
}

cloud_terrastodon_registry::register_thing!(JobShowCommand);
cloud_terrastodon_registry::register_agent_command!(JobShowCommand, ask_by_default: false, effects = [Read]);
