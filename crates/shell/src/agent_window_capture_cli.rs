use facet::Facet;

/// Save a new PNG. Optional region is x,y,width,height in physical client pixels.
#[derive(Debug, Facet)]
pub struct AgentWindowCaptureArgs {
    #[facet(figue::positional)]
    pub path: std::path::PathBuf,
    #[facet(figue::named)]
    pub region: Option<String>,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowCaptureArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowCaptureArgs, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    AgentWindowCaptureArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowCaptureArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
