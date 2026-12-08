use crate::ShellCommandContextRequirement;
use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct DebugCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(DebugCommand);
cloud_terrastodon_registry::register_agent_command!(DebugCommand, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    DebugCommand,
    ShellCommandContextRequirement::new::<DebugCommand>().with_notebook_local_write(true),
);
