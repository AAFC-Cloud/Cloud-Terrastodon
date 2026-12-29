use crate::RuleCheckMode;
use crate::RuleEvaluationOutcome;
use crate::RulePolicySnapshot;
use facet::Facet;

#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct RuleAuditWitness {
    pub snapshot_id: String,
    pub mode: RuleCheckMode,
    /// One outcome per entry in the snapshot, in that exact order.
    pub outcomes: Vec<RuleEvaluationOutcome>,
    /// Filled only when reading history. None means metadata unavailable/pruned.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub snapshot: Option<RulePolicySnapshot>,
}

cloud_terrastodon_registry::register_thing!(RuleAuditWitness);
