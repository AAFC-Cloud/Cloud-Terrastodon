use crate::ExpressionSurface;
use facet::Facet;
use uuid::Uuid;

/// Ambient notebook, cell, thread, turn, and tool-call identifiers evaluated
/// against scoped authorization decisions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Facet)]
pub struct OperationAuthorizationScopeContext {
    /// Allocated by the execution host for one invocation, including repeated rows.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub attempt_id: Option<Uuid>,
    #[facet(default)]
    pub surface: Option<ExpressionSurface>,
    #[facet(default)]
    pub notebook_id: Option<String>,
    #[facet(default)]
    pub cell_id: Option<String>,
    #[facet(default)]
    pub cell_run_id: Option<String>,
    #[facet(default)]
    pub expression_digest: Option<String>,
    #[facet(default)]
    pub thread_id: Option<String>,
    #[facet(default)]
    pub turn_id: Option<String>,
    #[facet(default)]
    pub tool_call_id: Option<String>,
}

impl OperationAuthorizationScopeContext {
    pub fn with_surface(mut self, surface: ExpressionSurface) -> Self {
        self.surface = Some(surface);
        self
    }
    /// Attach the active notebook identifier to this scope context.
    pub fn with_notebook_id(mut self, notebook_id: impl Into<String>) -> Self {
        self.notebook_id = Some(notebook_id.into());
        self
    }

    /// Attach the active notebook cell identifier to this scope context.
    pub fn with_cell_id(mut self, cell_id: impl Into<String>) -> Self {
        self.cell_id = Some(cell_id.into());
        self.cell_run_id = None;
        self.expression_digest = None;
        self
    }

    /// Allocate an identity before review. The same context travels through dispatch
    /// and all continuation work for this play of the cell.
    pub fn with_new_cell_run(mut self, expression_digest: String) -> Self {
        self.cell_run_id = Some(Uuid::new_v4().to_string());
        self.expression_digest = Some(expression_digest);
        self
    }

    /// Attach a fresh unique cell execution identifier to this scope context.
    pub fn with_fresh_cell_id(self) -> Self {
        self.with_cell_id(Uuid::new_v4().to_string())
    }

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

    /// Attach a fresh unique turn identifier to this scope context.
    pub fn with_fresh_turn_id(self) -> Self {
        self.with_turn_id(Uuid::new_v4().to_string())
    }

    /// Attach the active tool-call identifier to this scope context.
    pub fn with_tool_call_id(mut self, tool_call_id: impl Into<String>) -> Self {
        self.tool_call_id = Some(tool_call_id.into());
        self
    }

    /// Attach a fresh unique tool-call identifier to this scope context.
    pub fn with_fresh_tool_call_id(self) -> Self {
        self.with_tool_call_id(Uuid::new_v4().to_string())
    }

    /// Return the active notebook identifier, falling back to `thread_id` for
    /// paired Agent Chat turns and legacy thread-scoped decision logs.
    pub fn effective_notebook_id(&self) -> Option<&str> {
        self.notebook_id.as_deref().or(self.thread_id.as_deref())
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationScopeContext);
