use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct InfoCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(InfoCommand);
cloud_terrastodon_registry::register_agent_command!(InfoCommand, ask_by_default: true, effects = [Write]);
