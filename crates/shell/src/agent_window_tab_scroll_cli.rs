use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabScrollArgs {
    #[facet(figue::positional)]
    pub tab: u64,
    #[facet(figue::named)]
    pub fraction: Option<f32>,
    #[facet(figue::named)]
    pub offset_y: Option<f32>,
    #[facet(figue::named)]
    pub pid: Option<u32>,
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabScrollArgs);
cloud_terrastodon_registry::register_agent_command!(AgentWindowTabScrollArgs, ask_by_default:true,effects=[Write]);
crate::register_shell_command_context!(
    AgentWindowTabScrollArgs,
    crate::ShellCommandContextRequirement::new::<AgentWindowTabScrollArgs>()
        .with_required_contexts(&[crate::ShellContextKind::InteractiveTerminal]),
);
