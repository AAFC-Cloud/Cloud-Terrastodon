use super::*;

use cloud_terrastodon_ollama_types::OllamaToolCall;
use facet::Facet;
#[derive(Clone, Debug, Facet)]
pub struct ChatToolCall {
    pub id: ChatCallId,
    pub proposal: OllamaToolCall,
    pub stages: Vec<ChatReviewStage>,
    pub execution: ChatGate,
    pub disclosure: ChatGate,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub review: Option<ChatReviewChoice>,
    pub outcome: ChatOutcome,
    pub max_share_tokens: Option<u64>,
    pub model_reply: Option<ChatMessage>,
}
impl ChatToolCall {
    pub fn expression(&self) -> eyre::Result<String> {
        let f = &self.proposal.function;
        eyre::ensure!(
            f.name.as_str() == crate::AgentApprovalTarget::SHELL_TOOL_NAME
                && f.arguments.len() == 1,
            "Expected shell_execute with one command"
        );
        let arg = f
            .arguments
            .get("command")
            .ok_or_else(|| eyre::eyre!("Missing command"))?;
        eyre::ensure!(arg.as_ref().len() <= 16384, "Command too long");
        Ok(facet_json::from_str(arg.as_ref())?)
    }
    pub fn reply(&self, text: impl Into<String>) -> ChatMessage {
        use cloud_terrastodon_ollama_types::{OllamaMessage, OllamaMessageRole};
        let mut msg = OllamaMessage::new(OllamaMessageRole::Tool, text);
        msg.tool_call_id = self.proposal.id.clone();
        msg.tool_name = Some(self.proposal.function.name.as_str().into());
        ChatMessage::new(cloud_terrastodon_execution::ExecutionOrigin::Agent, msg)
    }
}
