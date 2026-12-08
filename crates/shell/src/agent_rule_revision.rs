use crate::AgentRuleDefinition;
use crate::AgentRuleId;
use crate::AgentRuleState;
use eyre::Result;
use facet::Facet;

/// An immutable rule definition and the review decision specific to it.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentRuleRevision {
    pub revision: u32,
    pub definition: AgentRuleDefinition,
    #[facet(default)]
    pub state: AgentRuleState,
    /// Recomputed when a saved selector cannot bind to the current command schema.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub diagnostic: Option<String>,
}

impl AgentRuleRevision {
    pub(crate) fn validate(&mut self, id: &AgentRuleId) -> Result<()> {
        self.definition.validate_namespace(id)?;
        self.diagnostic = if let AgentRuleDefinition::Command(rule) = &mut self.definition {
            match rule.resolve() {
                Ok(resolved) => {
                    *rule = resolved;
                    None
                }
                Err(error) => Some(format!("{error:#}")),
            }
        } else {
            None
        };
        Ok(())
    }
}
