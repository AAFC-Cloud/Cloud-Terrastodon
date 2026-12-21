use crate::AgentRuleId;
use crate::RuleVerdict;
use facet::Facet;
use std::fmt;

/// A rule that contributed a decision, in evaluation order. No rule source
/// or interpolated account/resource values are retained in history.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
pub struct RuleContribution {
    pub id: AgentRuleId,
    pub verdict: RuleVerdict,
}

impl fmt::Display for RuleContribution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = match self.verdict {
            RuleVerdict::Ask => "require review",
            verdict => verdict.label(),
        };
        write!(f, "{} ({action})", self.id)
    }
}

cloud_terrastodon_registry::register_thing!(RuleContribution);
