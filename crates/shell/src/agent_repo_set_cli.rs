use facet::Facet;

/// Choose the Cloud Terrastodon checkout or record a named Git location.
#[derive(Debug, Facet)]
pub struct AgentRepoSetArgs {
    #[facet(figue::positional)]
    pub path: std::path::PathBuf,
    /// Named Git checkout (location only). Omit for Cloud Terrastodon.
    #[facet(figue::named, default)]
    pub name: Option<String>,
}
cloud_terrastodon_registry::register_thing!(AgentRepoSetArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRepoSetArgs, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    AgentRepoSetArgs,
    crate::ShellCommandContextRequirement::new::<AgentRepoSetArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
