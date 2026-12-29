use crate::AgentApprovalRule;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationStalePermit;
use facet::Facet;
use jiff::Timestamp;

/// The explanation and decision for one stage of an agent shell expression.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentCommandRuleEvaluation {
    /// An explicit require-review rule only accepts a confirmation for this attempt.
    #[facet(default)]
    pub requires_confirmation: bool,
    /// Interactive fallback when no rule or authorization applies.
    pub fallback_rule: AgentApprovalRule,
    /// Decision after evaluating active `ct` shell rules and recorded permits.
    pub configured_rule: AgentApprovalRule,
    /// Decision presented to this reviewer for the current invocation.
    pub effective_rule: AgentApprovalRule,
    /// IDs of rules that matched and emitted a decision for this stage.
    #[facet(default)]
    pub matched_rule_ids: Vec<String>,
    /// Diagnostic reason or permit note supplied by the winning rule or log entry.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub decision_reason: Option<String>,
    /// Identify the exact denying revision without recording its source in chat history.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub denial_rule: Option<crate::RuleRevisionRef>,
    /// Most recent matching grant timestamp from the decision log, if any.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub last_granted_at: Option<Timestamp>,
    /// Stale permit diagnostic when a stored permit no longer covers the current subspace.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub stale_permit: Option<OperationAuthorizationStalePermit>,
    /// Active permit from a rule or decision log that authorizes this stage, if any.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub matched_permit: Option<OperationAuthorizationPermitDetails>,
    /// Current usage count recorded for [`Self::matched_permit`], if sourced from the decision log.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub matched_permit_uses: Option<u64>,
}

cloud_terrastodon_registry::register_thing!(AgentCommandRuleEvaluation);
