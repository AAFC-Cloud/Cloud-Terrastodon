use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use facet::Facet;

/// A decision rule for a named Agent Chat approval gate.
#[derive(Debug, Facet)]
pub struct AgentApprovalEntry {
    pub target: AgentApprovalTarget,
    pub rule: AgentApprovalRule,
}
