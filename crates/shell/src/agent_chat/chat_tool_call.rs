use super::*;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use facet::Facet;
#[derive(Clone, Debug, Facet)]
pub struct ChatToolCall {
    pub id: ChatCallId,
    pub proposal: OllamaToolCall,
    #[facet(skip)]
    pub turn_started_at_revision: Option<u64>,
    pub stages: Vec<ChatReviewStage>,
    pub execution: ChatGate,
    pub disclosure: ChatGate,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub review: Option<ChatReviewChoice>,
    #[facet(default,skip_serializing_if=Option::is_none)]
    pub binding: Option<super::ChatBinding>,
    #[facet(skip)]
    pub dispatched_at: Option<jiff::Timestamp>,
    #[facet(skip)]
    pub execution_millis: u64,
    pub outcome: ChatOutcome,
    #[facet(default,skip_serializing_if=Option::is_none)]
    pub withheld_budget: Option<(u64, u64)>,
    pub max_share_tokens: Option<u64>,
    pub model_reply: Option<ChatMessage>,
}
impl ChatToolCall {
    /// Distinguish a blocked prepared command from a failed parse.
    pub fn execution_denied(&self) -> bool {
        self.execution == ChatGate::Denied
            && !self.stages.is_empty()
            && matches!(self.outcome, ChatOutcome::Rejected(_))
    }

    pub fn denial_rule(&self) -> Option<&crate::RuleRevisionRef> {
        if !self.execution_denied() {
            return None;
        }
        let text = self.local_text()?;
        self.stages
            .iter()
            .filter_map(|s| {
                let evaluation = &s.review.evaluation;
                let reason = evaluation.decision_reason.as_deref()?;
                if !text.ends_with(reason) {
                    return None;
                }
                evaluation.denial_rule.as_ref()
            })
            .next()
    }

    /// Retrieve source only if the active policy still contains the exact denying revision.
    pub fn denial_with_rule(&self, policy: &crate::AgentApprovalPolicy) -> Option<String> {
        let expected = self.denial_rule()?;
        let entry = policy
            .shell_rules()
            .iter()
            .find(|entry| entry.id == expected.id)?;
        if &crate::RuleRevisionRef::from(entry) != expected {
            return None;
        }
        Some(format!(
            "{}\nRule definition:\n{}",
            self.local_text()?,
            entry.expression.diagnostic_definition()
        ))
    }

    pub const SHELL_TOOL_NAME: &'static str = "shell_execute";
    pub(super) fn finish_interval(&mut self, end: jiff::Timestamp) {
        if let Some(start) = self.dispatched_at.take() {
            self.execution_millis = self
                .execution_millis
                .saturating_add((end.as_millisecond() - start.as_millisecond()).max(0) as u64);
        }
    }
    pub fn expression(&self) -> eyre::Result<String> {
        let f = &self.proposal.function;
        eyre::ensure!(
            f.name.as_str() == Self::SHELL_TOOL_NAME && f.arguments.len() == 1,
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
        use cloud_terrastodon_ollama_types::OllamaMessage;
        use cloud_terrastodon_ollama_types::OllamaMessageRole;
        let mut msg = OllamaMessage::new(OllamaMessageRole::Tool, text);
        msg.tool_call_id = self.proposal.id.clone();
        msg.tool_name = Some(self.proposal.function.name.as_str().into());
        ChatMessage::new(cloud_terrastodon_execution::ExecutionOrigin::Agent, msg)
    }
}
