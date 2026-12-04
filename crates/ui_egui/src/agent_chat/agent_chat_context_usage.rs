/// What Ollama has reported about token usage and capacity for one thread.
pub(super) struct AgentChatContextUsage {
    /// Prompt and generated tokens from the last completed model response.
    pub last_used_tokens: Option<u64>,
    pub context_tokens: Option<u64>,
    /// True for the observed runner allocation. Otherwise this is the model's advertised maximum.
    pub is_loaded_context: bool,
}
