use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::CommandProfileId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Inspect a rule's definition, status and revisions.
#[derive(Debug, Facet)]
pub struct AgentRuleShowArgs {
    /// Rule ID.
    #[facet(figue::positional)]
    pub id: AgentRuleId,
    /// Profile containing the rule. Omit for the active profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
}

impl AgentRuleShowArgs {
    pub fn command(&self) -> String {
        let mut command = format!("agent rule show {}", self.id);
        if let Some(profile) = &self.profile {
            command.push_str(&format!(" --profile {profile}"));
        }
        command
    }

    pub(crate) fn invoke(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let policy = store.load()?;
        let profile = self.profile.unwrap_or_default();
        let record = policy
            .profile_records(&profile)?
            .iter()
            .find(|record| record.id == self.id)
            .ok_or_else(|| {
                eyre::eyre!(
                    "Unknown rule {} in profile {}",
                    self.id,
                    policy.resolve_id(&profile)
                )
            })?;
        Ok(CliOutput::facet(record.clone()))
    }
    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        <AgentRuleRecord>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRuleShowArgs, ask_by_default: true, effects = [Read]);
crate::register_shell_command_context!(
    AgentRuleShowArgs,
    ShellCommandContextRequirement::new::<AgentRuleShowArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
