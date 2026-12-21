use crate::AgentRuleDefinition;
use crate::AgentRuleId;
use crate::AgentRuleRevision;
use crate::AgentRuleState;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// The latest revision of a rule and any reviewed revision still in force.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentRuleRecord {
    pub id: AgentRuleId,
    pub current: AgentRuleRevision,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub previous: Option<AgentRuleRevision>,
}

impl AgentRuleRecord {
    pub fn mandatory(&self) -> bool {
        crate::agent_rule_catalog::AgentRuleCatalog::mandatory(self.id.as_str())
    }

    /// Only inactive, non-shipped rules can be removed without changing live permissions.
    pub fn can_delete(&self) -> bool {
        !matches!(
            self.current.definition,
            AgentRuleDefinition::BuiltInShell { .. }
        ) && self.enabled_revision().is_none()
    }

    pub fn active(&self) -> Option<&AgentRuleRevision> {
        self.enabled_revision()
            .filter(|revision| revision.diagnostic.is_none())
    }

    fn enabled_revision(&self) -> Option<&AgentRuleRevision> {
        match self.current.state {
            AgentRuleState::Enabled => Some(&self.current),
            AgentRuleState::DisabledAwaitingReview => self.previous.as_ref(),
            AgentRuleState::Disabled => None,
        }
    }

    pub(crate) fn replace(&mut self, revision: u32, definition: AgentRuleDefinition) {
        self.previous = self.enabled_revision().cloned();
        self.current = AgentRuleRevision {
            revision,
            definition,
            state: AgentRuleState::DisabledAwaitingReview,
            diagnostic: None,
        };
    }

    pub(crate) fn review(&mut self, revision: u32, enabled: bool) -> Result<()> {
        ensure!(
            revision == self.current.revision,
            "rule {} is at revision {}; reload it before reviewing revision {revision}",
            self.id,
            self.current.revision,
        );
        if enabled {
            ensure!(
                self.current.diagnostic.is_none(),
                "rule {} cannot be enabled while its command or arguments are unresolved",
                self.id,
            );
        }
        self.current.state = if enabled {
            AgentRuleState::Enabled
        } else {
            AgentRuleState::Disabled
        };
        self.previous = None;
        Ok(())
    }

    pub(crate) fn validate(&mut self) -> Result<()> {
        ensure!(
            self.current.revision != 0,
            "rule {} has revision zero",
            self.id
        );
        self.current.validate(&self.id)?;
        if let Some(previous) = &mut self.previous {
            ensure!(
                self.current.state == AgentRuleState::DisabledAwaitingReview
                    && previous.state == AgentRuleState::Enabled
                    && previous.revision != 0
                    && previous.revision < self.current.revision,
                "rule {} has an invalid previous revision",
                self.id,
            );
            previous.validate(&self.id)?;
        }
        Ok(())
    }
}
