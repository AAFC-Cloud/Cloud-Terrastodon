use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use facet::Facet;
use facet_value::Value;

/// An explicit positive predicate, not a grant or inferred policy scope.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum StructuredRuleCondition {
    Origin(ExecutionOrigin),
    Operation(String),
    ChatId(String),
    NotebookId(String),
    ReadOnly,
    ExactArguments(CanonicalOperationArguments),
    ArgumentEquals { name: String, value: Value },
    DisclosureOutcome(ResultDisclosureOutcomeKind),
}

cloud_terrastodon_registry::register_thing!(StructuredRuleCondition);
