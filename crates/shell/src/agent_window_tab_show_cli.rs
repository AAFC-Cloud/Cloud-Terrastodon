use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabShowArgs {
    #[facet(figue::positional)]
    pub tab: u64,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowTabShowArgs, ask_by_default:true,effects=[Read]);
crate::register_shell_command_context!(
    AgentWindowTabShowArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowTabShowArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
