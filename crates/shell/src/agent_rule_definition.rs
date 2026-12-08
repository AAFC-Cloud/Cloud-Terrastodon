use crate::AgentBuiltInRule;
use crate::AgentCommandRule;
use crate::AgentRuleId;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// The condition and decision that a rule revision controls.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AgentRuleDefinition {
    BuiltIn(AgentBuiltInRule),
    Command(AgentCommandRule),
}

impl AgentRuleDefinition {
    pub(crate) fn validate_namespace(&self, id: &AgentRuleId) -> Result<()> {
        match self {
            Self::BuiltIn(rule) => ensure!(
                id.as_str() == rule.id(),
                "built-in rule definition does not match its ID {id}"
            ),
            Self::Command(_) => id.require_user_id()?,
        }
        Ok(())
    }
}
