use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct ErrorCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(ErrorCommand);
cloud_terrastodon_registry::register_agent_command!(ErrorCommand, ask_by_default: true, effects = [Write]);
