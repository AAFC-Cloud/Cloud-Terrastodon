use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::CommandProfileId;
use crate::RuleCheckId;
use crate::RuleHistoryEntry;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Inspect recent execution and disclosure checks across this workspace's
/// notebooks and chats. History excludes argument values and tool output.
#[derive(Clone, Debug, Default, Facet)]
pub struct SafetyHistoryArgs {
    /// Filter by rule profile. Omit to include all profiles.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Show only checks where this rule contributed to the recorded decision.
    #[facet(figue::named)]
    pub rule: Option<AgentRuleId>,
    /// Inspect one recorded authorization check by ID.
    #[facet(figue::named)]
    pub check: Option<RuleCheckId>,
}

impl SafetyHistoryArgs {
    pub fn list(&self, store: &AgentApprovalStore) -> Result<Vec<RuleHistoryEntry>> {
        let mut profile = self.profile.clone();
        if profile
            .as_ref()
            .is_some_and(CommandProfileId::follows_active)
        {
            profile = Some(store.load()?.active_profile_id().clone());
        }
        store
            .history()
            .matching(profile.as_ref(), self.rule.as_ref(), self.check)
    }

    pub(crate) fn invoke(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.list(store)?))
    }
}

cloud_terrastodon_registry::register_thing!(SafetyHistoryArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyHistoryArgs, effects = [Read]);
crate::register_shell_command_context!(
    SafetyHistoryArgs,
    ShellCommandContextRequirement::new::<SafetyHistoryArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement,
        ])
        .with_rule_management(true),
);
