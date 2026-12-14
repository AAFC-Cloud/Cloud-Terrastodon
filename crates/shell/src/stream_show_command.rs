use facet::Facet;

#[derive(Clone, Facet)]
pub struct StreamShowCommand {
    /// Stream ID from `stream list`.
    #[facet(figue::positional)]
    pub id: String,
}

cloud_terrastodon_registry::register_thing!(StreamShowCommand);
cloud_terrastodon_registry::register_agent_command!(StreamShowCommand, ask_by_default: false, effects = [Read]);
