use facet::Facet;
#[derive(Clone, Facet)]
pub struct ScopePushCommand {}
cloud_terrastodon_registry::register_thing!(ScopePushCommand);
cloud_terrastodon_registry::register_agent_command!(ScopePushCommand,ask_by_default:false,effects=[]);
crate::register_shell_command_context!(
    ScopePushCommand,
    crate::ShellCommandContextRequirement::new::<ScopePushCommand>()
        .with_required_contexts(&[crate::ShellContextKind::ShellWorkspace]),
);
