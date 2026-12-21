use crate::AgentApprovalStore;
use crate::AgentProfileDetails;
use crate::AgentProfileSummary;
use crate::CommandProfileId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show profile rules and the notebooks that use them.
#[derive(Debug, Facet)]
pub struct AgentProfileShowArgs {
    /// Named rule profile to inspect.
    #[facet(figue::positional)]
    pub id: CommandProfileId,
}

impl AgentProfileShowArgs {
    pub fn command(&self) -> String {
        format!("agent profile show {}", self.id)
    }

    pub(crate) fn invoke(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let policy = store.load()?;
        let profile = AgentProfileSummary::from_policy(&policy, &self.id)?;
        let notebooks = store
            .notebook_store()
            .list()?
            .into_iter()
            .filter(|book| {
                policy.resolve_id(&book.human_profile_id) == &profile.id
                    || policy.resolve_id(&book.agent_profile_id) == &profile.id
            })
            .collect();
        let rules = policy.profile_records(&profile.id)?.to_vec();
        Ok(CliOutput::facet(AgentProfileDetails {
            profile,
            rules,
            notebooks,
        }))
    }
    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        <AgentProfileDetails>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentProfileShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentProfileShowArgs, ask_by_default: true, effects = [Read]);
crate::register_shell_command_context!(
    AgentProfileShowArgs,
    ShellCommandContextRequirement::new::<AgentProfileShowArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
