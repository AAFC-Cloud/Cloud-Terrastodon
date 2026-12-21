use crate::AgentApprovalStore;
use crate::AgentProfileSummary;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List named rule profiles and the active selection.
#[derive(Debug, Facet)]
pub struct AgentProfileListArgs {}

impl AgentProfileListArgs {
    pub(crate) fn invoke(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let policy = store.load()?;
        let rows = policy
            .profile_ids()?
            .iter()
            .map(|id| AgentProfileSummary::from_policy(&policy, id))
            .collect::<Result<Vec<_>>>()?;
        Ok(CliOutput::facet(rows))
    }
    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        <Vec<AgentProfileSummary>>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentProfileListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentProfileListArgs, ask_by_default: true, effects = [Read]);
crate::register_shell_command_context!(
    AgentProfileListArgs,
    ShellCommandContextRequirement::new::<AgentProfileListArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
