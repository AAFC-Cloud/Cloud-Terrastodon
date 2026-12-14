use facet::Facet;

/// Export a chat transcript. Use --context for the model payload and --copy for the clipboard.
#[derive(Debug, Facet)]
pub struct AgentWindowHistoryArgs {
    #[facet(figue::positional)]
    pub id: crate::AgentChatThreadId,
    #[facet(figue::named, default)]
    pub context: bool,
    #[facet(figue::named, default)]
    pub copy: bool,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowHistoryArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowHistoryArgs, ask_by_default: true, effects = [Write]);
crate::register_shell_command_context!(
    AgentWindowHistoryArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowHistoryArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
