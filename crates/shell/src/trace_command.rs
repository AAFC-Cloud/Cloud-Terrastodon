use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct TraceCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(TraceCommand);
cloud_terrastodon_registry::register_agent_command!(TraceCommand, ask_by_default: true, effects = [Write]);
