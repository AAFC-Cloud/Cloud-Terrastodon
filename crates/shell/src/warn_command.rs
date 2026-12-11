use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct WarnCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(WarnCommand);
cloud_terrastodon_registry::register_agent_command!(WarnCommand, ask_by_default: true, effects = [Write]);
