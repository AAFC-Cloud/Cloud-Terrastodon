use crate::AgentApprovalPolicy;
use crate::CommandProfileId;
use eyre::Result;
use facet::Facet;

/// The current selection and reviewed-rule counts in the profile inventory.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct AgentProfileSummary {
    pub id: CommandProfileId,
    pub active: bool,
    pub enabled: usize,
    pub awaiting_review: usize,
}

impl AgentProfileSummary {
    pub fn from_policy(policy: &AgentApprovalPolicy, id: &CommandProfileId) -> Result<Self> {
        let records = policy.profile_records(id)?;
        let id = policy.resolve_id(id);
        Ok(Self {
            id: id.clone(),
            active: id == policy.active_profile_id(),
            enabled: records.iter().filter(|r| r.active().is_some()).count(),
            awaiting_review: records
                .iter()
                .filter(|r| r.current.state == crate::AgentRuleState::DisabledAwaitingReview)
                .count(),
        })
    }
}
cloud_terrastodon_registry::register_thing!(AgentProfileSummary);
