use super::agent_chat_review::AgentChatReview;
use teamy_tracing::DiagnosticReport;

/// Messages from the background job of one chat turn to its thread UI.
pub(super) enum AgentChatTurnEvent {
    Delta(String),
    Tool(String),
    Review(AgentChatReview),
    Finished(Result<String, DiagnosticReport>),
}
