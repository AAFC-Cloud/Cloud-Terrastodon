use crate::AgentShellStageEvaluation;
use cloud_terrastodon_execution::{CanonicalOperationArguments, ResolvedAuthenticationScope};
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
