use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabListArgs {
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowTabListArgs, ask_by_default:true,effects=[Read]);
crate::register_shell_command_context!(
    AgentWindowTabListArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowTabListArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
