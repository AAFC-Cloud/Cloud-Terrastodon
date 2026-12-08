use crate::OperationAuthorizationScopeContext;
use facet::Facet;
use std::fmt;

/// Lifetime and boundary over which an authorization decision applies.
///
/// [`Self::Global`] and [`Self::Thread`] decisions persist across restarts in
/// the append-only decision log. [`Self::Turn`] and [`Self::ToolCall`]
/// decisions remain in memory for the active execution only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationScope {
    Global,
    Thread(String),
    Turn(String),
    ToolCall(String),
}

impl OperationAuthorizationScope {
    /// Return whether decisions at this scope should be persisted to disk.
    pub fn is_persistent(&self) -> bool {
        matches!(self, Self::Global | Self::Thread(_))
    }

    /// Return whether this scope applies to the supplied ambient execution context.
    pub fn matches(&self, context: &OperationAuthorizationScopeContext) -> bool {
        match self {
            Self::Global => true,
            Self::Thread(id) => context.thread_id.as_deref() == Some(id.as_str()),
            Self::Turn(id) => context.turn_id.as_deref() == Some(id.as_str()),
            Self::ToolCall(id) => context.tool_call_id.as_deref() == Some(id.as_str()),
        }
    }
}

impl fmt::Display for OperationAuthorizationScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Global => f.write_str("global"),
            Self::Thread(id) => write!(f, "thread:{id}"),
            Self::Turn(id) => write!(f, "turn:{id}"),
            Self::ToolCall(id) => write!(f, "tool-call:{id}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationScope);

#[cfg(test)]
mod tests {
    use super::OperationAuthorizationScope;
    use crate::OperationAuthorizationScopeContext;

    #[test]
    fn distinguishes_persistent_and_ephemeral_scopes() {
        assert!(OperationAuthorizationScope::Global.is_persistent());
        assert!(OperationAuthorizationScope::Thread("thread-1".to_owned()).is_persistent());
        assert!(!OperationAuthorizationScope::Turn("turn-1".to_owned()).is_persistent());
        assert!(!OperationAuthorizationScope::ToolCall("call-1".to_owned()).is_persistent());
    }

    #[test]
    fn matches_scope_against_ambient_context() {
        let context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_turn_id("turn-2")
            .with_tool_call_id("call-3");

        assert!(OperationAuthorizationScope::Global.matches(&context));
        assert!(OperationAuthorizationScope::Thread("thread-1".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::Thread("thread-other".to_owned()).matches(&context));
        assert!(OperationAuthorizationScope::Turn("turn-2".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::Turn("turn-other".to_owned()).matches(&context));
        assert!(OperationAuthorizationScope::ToolCall("call-3".to_owned()).matches(&context));
        assert!(!OperationAuthorizationScope::ToolCall("call-other".to_owned()).matches(&context));

        let empty = OperationAuthorizationScopeContext::default();
        assert!(OperationAuthorizationScope::Global.matches(&empty));
        assert!(!OperationAuthorizationScope::Thread("thread-1".to_owned()).matches(&empty));
        assert!(!OperationAuthorizationScope::Turn("turn-2".to_owned()).matches(&empty));
        assert!(!OperationAuthorizationScope::ToolCall("call-3".to_owned()).matches(&empty));
    }

    #[test]
    fn formats_scopes_for_diagnostics() {
        assert_eq!(OperationAuthorizationScope::Global.to_string(), "global");
        assert_eq!(
            OperationAuthorizationScope::Thread("abc".to_owned()).to_string(),
            "thread:abc"
        );
        assert_eq!(
            OperationAuthorizationScope::Turn("def".to_owned()).to_string(),
            "turn:def"
        );
        assert_eq!(
            OperationAuthorizationScope::ToolCall("ghi".to_owned()).to_string(),
            "tool-call:ghi"
        );
    }
}
