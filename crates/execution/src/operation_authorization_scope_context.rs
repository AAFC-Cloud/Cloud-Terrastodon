use facet::Facet;

/// Ambient thread, turn, and tool-call identifiers evaluated against scoped
/// authorization decisions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Facet)]
pub struct OperationAuthorizationScopeContext {
    #[facet(default)]
    pub thread_id: Option<String>,
    #[facet(default)]
    pub turn_id: Option<String>,
    #[facet(default)]
    pub tool_call_id: Option<String>,
}

impl OperationAuthorizationScopeContext {
    /// Attach the active thread identifier to this scope context.
    pub fn with_thread_id(mut self, thread_id: impl Into<String>) -> Self {
        self.thread_id = Some(thread_id.into());
        self
    }

    /// Attach the active turn identifier to this scope context.
    pub fn with_turn_id(mut self, turn_id: impl Into<String>) -> Self {
        self.turn_id = Some(turn_id.into());
        self
    }

    /// Attach the active tool-call identifier to this scope context.
    pub fn with_tool_call_id(mut self, tool_call_id: impl Into<String>) -> Self {
        self.tool_call_id = Some(tool_call_id.into());
        self
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationScopeContext);
