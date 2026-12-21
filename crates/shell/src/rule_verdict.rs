use crate::AgentApprovalRule;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use facet::Facet;

/// A profile decision. Tests can report Abstain before the interactive Ask fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum RuleVerdict {
    Permit,
    Deny,
    Ask,
    Abstain,
}

impl RuleVerdict {
    pub fn effective(self) -> Self {
        match self {
            Self::Abstain => Self::Ask,
            verdict => verdict,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Permit => "permit",
            Self::Deny => "deny",
            Self::Ask => "ask",
            Self::Abstain => "abstain",
        }
    }
}

impl From<AgentApprovalRule> for RuleVerdict {
    fn from(rule: AgentApprovalRule) -> Self {
        match rule {
            AgentApprovalRule::Allow => Self::Permit,
            AgentApprovalRule::Deny => Self::Deny,
            AgentApprovalRule::Ask => Self::Ask,
        }
    }
}

impl From<OperationAuthorizationDecision> for RuleVerdict {
    fn from(decision: OperationAuthorizationDecision) -> Self {
        Self::from(&decision)
    }
}

impl From<&OperationAuthorizationDecision> for RuleVerdict {
    fn from(decision: &OperationAuthorizationDecision) -> Self {
        match decision {
            OperationAuthorizationDecision::Abstain => Self::Abstain,
            OperationAuthorizationDecision::Permit(_) => Self::Permit,
            OperationAuthorizationDecision::Deny(_) => Self::Deny,
            OperationAuthorizationDecision::Ask(_) => Self::Ask,
        }
    }
}
cloud_terrastodon_registry::register_thing!(RuleVerdict);
