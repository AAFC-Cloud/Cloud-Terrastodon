use crate::AgentApprovalRule;
use facet::Facet;

/// The explanation and decision for one stage of an agent shell expression.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentCommandRuleEvaluation {
    /// Existing command-level override or built-in default.
    pub fallback_rule: AgentApprovalRule,
    /// Decision after evaluating active `ct` shell rules.
    pub configured_rule: AgentApprovalRule,
    /// Decision after applying the force-review setting and interactive gates.
    pub effective_rule: AgentApprovalRule,
    /// IDs of rules that matched and emitted a decision for this stage.
    #[facet(default)]
    pub matched_rule_ids: Vec<String>,
    /// Diagnostic reason or permit note supplied by the winning rule.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub decision_reason: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AgentCommandRuleEvaluation);
