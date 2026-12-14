use facet::Facet;

/// List open chat IDs and titles.
#[derive(Debug, Facet)]
pub struct AgentWindowChatsArgs {
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowChatsArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowChatsArgs, ask_by_default: false, effects = [Read]);
crate::register_shell_command_context!(
    AgentWindowChatsArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowChatsArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
