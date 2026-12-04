use crate::standalone_shell_log_cli::StandaloneShellLogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct StandaloneShellInfoArgs {
    #[facet(flatten)]
    pub(crate) log: StandaloneShellLogArgs,
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellInfoArgs, ask_by_default: true, effects = [Write]);
