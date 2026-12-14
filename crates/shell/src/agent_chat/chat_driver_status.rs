use super::*;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ChatDriverStatus {
    #[facet(flatten)]
    pub status: ChatStatus,
    pub notebook: Option<crate::NotebookId>,
    pub owned: bool,
    pub next_action: String,
}
impl ChatStore {
    pub fn driver_status(&self, id: crate::AgentChatThreadId) -> Result<ChatDriverStatus> {
        use ChatState::*;
        let snapshot = self.snapshot(id)?;
        let owned = self.try_claim(id)?.is_none();
        let status = snapshot.status;
        let action = if status.paused {
            "resume"
        } else {
            match status.state {
                Idle | Failed(_) | Cancelled | Interrupted if status.pending > 0 => "deliver",
                Idle | Failed(_) | Cancelled | Interrupted => "send",
                AwaitingInference { .. }
                    if snapshot
                        .queue
                        .iter()
                        .any(|q| q.delivery == ChatDelivery::Steer) =>
                {
                    "steer"
                }
                AwaitingInference { .. } => "infer",
                Inferring | Executing(_) if owned => "observe",
                Inferring | Executing(_) => "mark-interrupted",
                Proposed(_) => "validate",
                Validated(_) => "authorize",
                AwaitingApproval { .. } => "decide-execution",
                Ready(_) => "dispatch",
                ReviewingOutput(_) => "review-output",
                AwaitingDisclosure { .. } => "decide-disclosure",
                Replying(_) => "reply",
            }
        };
        Ok(ChatDriverStatus {
            status,
            notebook: snapshot.driver,
            owned,
            next_action: action.to_owned(),
        })
    }
}
