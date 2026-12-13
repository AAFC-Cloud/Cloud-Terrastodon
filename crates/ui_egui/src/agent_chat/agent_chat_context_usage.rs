/// What Ollama has reported about token usage and capacity for one thread.
pub(super) struct AgentChatContextUsage {
    /// Prompt and generated tokens from the last completed model response.
    pub last_used_tokens: Option<u64>,
    /// The allocation last reported for the loaded Ollama runner.
    pub loaded_context_tokens: Option<u64>,
    /// The context window requested for the next turn through a thread override
    /// or the model default.
    pub requested_context_tokens: Option<u64>,
}
