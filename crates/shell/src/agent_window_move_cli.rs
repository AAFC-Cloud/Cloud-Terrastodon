use facet::Facet;

/// Move the window to screen coordinates in logical points.
#[derive(Debug, Facet)]
pub struct AgentWindowMoveArgs {
    #[facet(figue::named)]
    pub x: i32,
    #[facet(figue::named)]
    pub y: i32,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowMoveArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowMoveArgs, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    AgentWindowMoveArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowMoveArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
