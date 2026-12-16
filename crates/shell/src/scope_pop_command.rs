use facet::Facet;
#[derive(Clone, Facet)]
pub struct ScopePopCommand {}
cloud_terrastodon_registry::register_thing!(ScopePopCommand);
cloud_terrastodon_registry::register_agent_command!(ScopePopCommand,ask_by_default:false,effects=[]);
crate::register_shell_command_context!(
    ScopePopCommand,
    crate::ShellCommandContextRequirement::new::<ScopePopCommand>()
        .with_required_contexts(&[crate::ShellContextKind::ShellWorkspace]),
);
