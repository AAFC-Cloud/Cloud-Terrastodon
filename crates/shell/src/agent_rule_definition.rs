use crate::AgentRuleId;
use crate::RuleTarget;
use crate::ShellRuleExpression;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// The `ct` shell rule expression (or unmigrated legacy note) that a rule revision controls.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AgentRuleDefinition {
    /// A shipped immutable built-in `ct` shell rule (`built-in:` ID prefix).
    BuiltInShell {
        description: String,
        expression: ShellRuleExpression,
    },
    /// A user-authored `ct` shell rule evaluated in the constrained rule subshell.
    ///
    /// Rules evaluate against the unified tagged `$request` enum (`Execution` vs
    /// `ResultDisclosure`). Legacy persisted rules carrying an external `target`
    /// field are migrated on load by wrapping their expression in an explicit
    /// `$request | is Execution` or `$request | is ResultDisclosure` gate.
    Shell {
        #[facet(default, skip_serializing_if = Option::is_none)]
        target: Option<RuleTarget>,
        #[facet(default, skip_serializing_if = Option::is_none)]
        description: Option<String>,
        expression: ShellRuleExpression,
    },
    /// A legacy pre-revamp rule preserved on disk for operator review or replacement.
    /// Legacy entries never execute.
    Legacy { description: String },
}

impl AgentRuleDefinition {
    /// Migrate any legacy external `target` field into an explicit `$request`
    /// variant check on the rule expression itself.
    pub(crate) fn migrate_legacy_target(&mut self) -> Result<()> {
        if let Self::Shell {
            target, expression, ..
        } = self
            && let Some(legacy_target) = target.take()
        {
            *expression = expression.clone().wrap_for_legacy_target(legacy_target)?;
        }
        Ok(())
    }

    pub(crate) fn validate_namespace(&self, id: &AgentRuleId) -> Result<()> {
        match self {
            Self::BuiltInShell { .. } => ensure!(
                id.as_str().starts_with("built-in:"),
                "built-in rule definition requires the built-in: prefix on ID {id}"
            ),
            Self::Shell { .. } | Self::Legacy { .. } => id.require_user_id()?,
        }
        Ok(())
    }

    /// Return the executable `ct` shell rule expression when this revision is migrated.
    pub fn shell_expression(&self) -> Option<&ShellRuleExpression> {
        match self {
            Self::BuiltInShell { expression, .. } | Self::Shell { expression, .. } => {
                Some(expression)
            }
            Self::Legacy { .. } => None,
        }
    }

    /// Human-readable summary of this rule definition.
    pub fn summary(&self) -> String {
        match self {
            Self::BuiltInShell { description, .. } => description.clone(),
            Self::Shell {
                description: Some(description),
                ..
            } => description.clone(),
            Self::Shell {
                description: None, ..
            } => String::new(),
            Self::Legacy { description } => format!("Legacy rule: {description}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleDefinition);
