use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabPatchArgs {
    #[facet(figue::positional)]
    pub tab: u64,
    #[facet(figue::named)]
    pub patch: String,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabPatchArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowTabPatchArgs, ask_by_default:true,effects=[Write]);
crate::register_shell_command_context!(
    AgentWindowTabPatchArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowTabPatchArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
