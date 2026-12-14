use facet::Facet;
#[derive(Clone, Facet)]
pub struct VariableUnsetCommand {
    /// Workspace name to release.
    #[facet(figue::positional)]
    pub name: String,
}
cloud_terrastodon_registry::register_thing!(VariableUnsetCommand);
cloud_terrastodon_registry::register_agent_command!(VariableUnsetCommand,ask_by_default: true,effects=[Write]);
crate::register_shell_command_context!(
    VariableUnsetCommand,
    crate::ShellCommandContextRequirement::new::<VariableUnsetCommand>()
        .with_required_contexts(&[crate::ShellContextKind::ShellWorkspace]),
);
