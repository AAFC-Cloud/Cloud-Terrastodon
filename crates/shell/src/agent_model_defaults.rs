use facet::Facet;

/// Saved per-model default runner context window and tool-result sharing token limits.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Facet)]
pub struct AgentModelDefaults {
    /// Default Ollama runner context window (`options.num_ctx`) for threads using this model.
    /// `None` defers to Ollama's own runner/Modelfile default.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub context_tokens: Option<u64>,
    /// Default maximum estimated tokens automatically shared for a single tool result with this model.
    /// `None` inherits the global Agent Chat default.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub max_result_tokens: Option<usize>,
}

impl AgentModelDefaults {
    /// Whether this entry carries no saved defaults and can be omitted from the policy.
    pub const fn is_empty(self) -> bool {
        self.context_tokens.is_none() && self.max_result_tokens.is_none()
    }
}

cloud_terrastodon_registry::register_thing!(AgentModelDefaults);
