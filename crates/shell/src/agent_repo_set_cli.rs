use facet::Facet;

/// Choose the trusted Cloud Terrastodon checkout.
#[derive(Debug, Facet)]
pub struct AgentRepoSetArgs {
    #[facet(figue::positional)]
    pub path: std::path::PathBuf,
}
cloud_terrastodon_registry::register_thing!(AgentRepoSetArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRepoSetArgs, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    AgentRepoSetArgs,
    crate::ShellCommandContextRequirement::new::<AgentRepoSetArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
