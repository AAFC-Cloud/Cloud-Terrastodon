use crate::ShellRuleExpression;
use crate::StructuredRule;
use facet::Facet;

/// Source is always present, even when it cannot be represented by the editor.
#[derive(Debug, Clone, Facet)]
pub struct StructuredRuleConversion {
    pub source: ShellRuleExpression,
    pub structured: Option<StructuredRule>,
}

cloud_terrastodon_registry::register_thing!(StructuredRuleConversion);
