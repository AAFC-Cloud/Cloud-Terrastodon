use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabInvokeArgs {
    #[facet(figue::positional)]
    pub tab: u64,
    #[facet(figue::named)]
    pub generation: u64,
    #[facet(figue::named)]
    pub revision: u64,
    #[facet(figue::named)]
    pub node: String,
    #[facet(figue::named)]
    pub kind: String,
    #[facet(figue::named)]
    pub value: Option<String>,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabInvokeArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowTabInvokeArgs, ask_by_default:true,effects=[Write]);
crate::register_shell_command_context!(
    AgentWindowTabInvokeArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowTabInvokeArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
