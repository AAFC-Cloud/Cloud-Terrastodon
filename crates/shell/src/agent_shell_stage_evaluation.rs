use crate::AgentCommandRuleEvaluation;
use crate::AgentShellStage;
use facet::Facet;

/// The rule evaluation and invocation for one executable shell stage.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentShellStageEvaluation {
    pub stage: AgentShellStage,
    pub evaluation: AgentCommandRuleEvaluation,
}
