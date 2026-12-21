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
pub struct SafetyProfileListArgs {}

impl SafetyProfileListArgs {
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

cloud_terrastodon_registry::register_thing!(SafetyProfileListArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyProfileListArgs, effects = [Read]);
crate::register_shell_command_context!(
    SafetyProfileListArgs,
    ShellCommandContextRequirement::new::<SafetyProfileListArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
