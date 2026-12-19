use crate::AgentRuleDefinition;
use crate::AgentRuleId;
use crate::AgentRuleState;
use crate::CloudTerrastodonShellExpression;
use eyre::Result;
use facet::Facet;

/// An immutable rule definition and the review decision specific to it.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentRuleRevision {
    pub revision: u32,
    pub definition: AgentRuleDefinition,
    pub state: AgentRuleState,
    /// Recomputed when a saved rule expression fails static validation or needs migration.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub diagnostic: Option<String>,
}

impl AgentRuleRevision {
    pub(crate) fn validate(&mut self, id: &AgentRuleId) -> Result<()> {
        self.definition.validate_namespace(id)?;
        self.diagnostic = match &self.definition {
            AgentRuleDefinition::BuiltInShell { expression, .. }
            | AgentRuleDefinition::Shell { expression, .. } => {
                match expression
                    .as_str()
                    .parse::<CloudTerrastodonShellExpression>()
                    .and_then(|parsed| parsed.validate_for_rule_evaluation())
                {
                    Ok(()) => None,
                    Err(error) => Some(format!("{error:#}")),
                }
            }
            AgentRuleDefinition::Legacy { .. } => Some(
                "Legacy command rule format from before ct shell rules; rewrite as a shell rule or keep disabled."
                    .to_owned(),
            ),
        };
        if self.state == AgentRuleState::Enabled
            && let Some(error) = &self.diagnostic
        {
            eyre::bail!("Cannot enforce enabled rule {id}: {error}");
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleRevision);
