use crate::AgentRuleId;
use crate::ShellRuleExpression;
use facet::Facet;

/// One named authorization rule pairing a stable rule identifier with its
/// statically validated `ct` shell expression.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct ShellRuleEntry {
    /// Stable identifier stamped onto any decision emitted by this rule.
    pub id: AgentRuleId,
    /// Exact enabled catalogue revision, absent for ad-hoc or legacy entries.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub revision: Option<u32>,
    /// Statically validated `ct` shell expression evaluated for each request.
    pub expression: ShellRuleExpression,
}

cloud_terrastodon_registry::register_thing!(ShellRuleEntry);
