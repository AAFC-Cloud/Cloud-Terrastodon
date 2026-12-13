use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use std::time::Duration;
use teamy_tracing::DiagnosticReport;

/// Messages from the background job of one chat turn to its thread UI.
pub(super) enum AgentChatTurnEvent {
    Delta(String),
    ContextUsed(u64),
    GenerationRate(Option<AgentChatTokenRate>),
    OllamaPayload(Box<OllamaChatBody>),
    Tool {
        message: String,
        model_text: Option<String>,
        estimated_response_tokens: Option<u64>,
        duration: Option<Duration>,
        diagnostic: Option<DiagnosticReport>,
    },
    ToolCommand {
        command: String,
        log_run_id: u64,
    },
    PipelineReview(AgentChatPipelineReview),
    PipelineReviewRefreshed(Vec<AgentShellStageEvaluation>),
    PipelineRulesSaved,
    PipelinePermitsRecorded,
    PipelineStagePromoted {
        invocation: String,
        permission: AgentChatPipelinePermission,
    },
    PipelineDeferredReviewCompleted,
    AccountSignIn(AgentChatAccountSignIn),
    ToolResult(AgentChatToolResult),
    ToolResultStatus {
        index: usize,
        status: AgentChatToolResultStatus,
        model_text: Option<String>,
        estimated_response_tokens: Option<u64>,
    },
    Review(AgentChatReview),
    StoppedByDenial {
        reason: Option<String>,
    },
    Finished(Result<String, DiagnosticReport>),
}
