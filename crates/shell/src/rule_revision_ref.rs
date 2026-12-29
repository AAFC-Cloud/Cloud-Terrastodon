use crate::AgentRuleId;
use crate::ShellRuleEntry;
use facet::Facet;

/// Metadata only. The source digest identifies bytes, not availability or confidentiality.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct RuleRevisionRef {
    pub id: AgentRuleId,
    pub revision: Option<u32>,
    pub source_sha256: String,
    pub mandatory_baseline: bool,
}
impl From<&ShellRuleEntry> for RuleRevisionRef {
    fn from(entry: &ShellRuleEntry) -> Self {
        Self {
            id: entry.id.clone(),
            revision: entry.revision,
            source_sha256: cloud_terrastodon_ctmp::digest(entry.expression.as_str().as_bytes()),
            mandatory_baseline: crate::agent_rule_catalog::AgentRuleCatalog::mandatory(
                entry.id.as_str(),
            ),
        }
    }
}

cloud_terrastodon_registry::register_thing!(RuleRevisionRef);
