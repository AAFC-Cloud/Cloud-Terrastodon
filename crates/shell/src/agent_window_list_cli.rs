use facet::Facet;

/// List process IDs of reachable windows.
#[derive(Debug, Facet)]
pub struct AgentWindowListArgs {}
cloud_terrastodon_registry::register_thing!(AgentWindowListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowListArgs, ask_by_default: false, effects = [Read]);
crate::register_shell_command_context!(
    AgentWindowListArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowListArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
