use crate::AgentApprovalRule;
use crate::AgentCommandRule;
use facet::Facet;

/// The explanation and decision for one stage of an agent shell expression.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentCommandRuleEvaluation {
    /// Existing command-level override or built-in default.
    pub fallback_rule: AgentApprovalRule,
    /// Decision after evaluating command rules.
    pub configured_rule: AgentApprovalRule,
    /// Decision after applying the force-review setting.
    pub effective_rule: AgentApprovalRule,
    pub matched_rules: Vec<AgentCommandRule>,
    pub near_matches: Vec<AgentCommandRule>,
}
