use crate::AgentRuleId;
use crate::AgentRuleState;
use crate::RuleCommandSelection;
use crate::RuleOutcome;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::PipelineInputMatch;
use facet::Facet;
use jiff::Timestamp;

/// Offline authoring and inspection format. A draft must be compiled against
/// the command catalogue before it can participate in a policy preview.
#[derive(Clone, Debug, PartialEq, Eq, Facet)]
#[facet(deny_unknown_fields)]
pub struct StructuredRuleDraft {
    pub id: AgentRuleId,
    pub revision: u32,
    pub state: AgentRuleState,
    pub scope: OperationAuthorizationScope,
    pub commands: RuleCommandSelection,
    pub arguments: OperationAuthorizationArgumentMatch,
    pub pipeline: Option<PipelineInputMatch>,
    /// Both endpoints belong to the same interval, inclusive then exclusive.
    pub interval: Option<(Timestamp, Timestamp)>,
    pub outcome: RuleOutcome,
}
