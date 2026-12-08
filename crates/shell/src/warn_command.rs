use crate::ShellCommandContextRequirement;
use crate::log_args::LogArgs;
use facet::Facet;

#[derive(Facet)]
pub struct WarnCommand {
    #[facet(flatten)]
    pub(crate) log: LogArgs,
}

cloud_terrastodon_registry::register_thing!(WarnCommand);
cloud_terrastodon_registry::register_agent_command!(WarnCommand, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    WarnCommand,
    ShellCommandContextRequirement::new::<WarnCommand>().with_notebook_local_write(true),
);
