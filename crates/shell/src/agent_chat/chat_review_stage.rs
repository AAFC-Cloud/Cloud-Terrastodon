use crate::AgentShellStageEvaluation;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
#[derive(Clone, Debug, Facet)]
pub struct ChatReviewStage {
    pub review: AgentShellStageEvaluation,
    pub arguments: Option<CanonicalOperationArguments>,
    pub identity: Option<ResolvedAuthenticationScope>,
    pub effects: TransitiveActionSubspaceSnapshot,
}
impl From<AgentShellStageEvaluation> for ChatReviewStage {
    fn from(review: AgentShellStageEvaluation) -> Self {
        Self {
            arguments: review.stage.canonical_arguments.clone(),
            identity: review.stage.resolved_scope.clone(),
            effects: review.stage.subspace_snapshot(),
            review,
        }
    }
}

impl ChatReviewStage {
    /// Stage fields skipped by Facet are retained separately in the durable review.
    pub fn restored(&self) -> AgentShellStageEvaluation {
        let mut restored = self.review.clone();
        restored.stage.canonical_arguments = self.arguments.clone();
        restored.stage.resolved_scope = self.identity.clone();
        restored.stage.invocation_plan = Some(
            cloud_terrastodon_execution::InvocationPlan::from_snapshot(self.effects.clone()),
        );
        restored
    }
}
