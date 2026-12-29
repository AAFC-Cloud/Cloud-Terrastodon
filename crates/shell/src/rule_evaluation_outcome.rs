use crate::RuleVerdict;
use facet::Facet;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum RuleEvaluationOutcome {
    Permit,
    Deny,
    Ask,
    Abstain,
    Error,
    Cancelled,
    NotEvaluated,
}
impl From<RuleVerdict> for RuleEvaluationOutcome {
    fn from(value: RuleVerdict) -> Self {
        match value {
            RuleVerdict::Permit => Self::Permit,
            RuleVerdict::Deny => Self::Deny,
            RuleVerdict::Ask => Self::Ask,
            RuleVerdict::Abstain => Self::Abstain,
        }
    }
}

cloud_terrastodon_registry::register_thing!(RuleEvaluationOutcome);
