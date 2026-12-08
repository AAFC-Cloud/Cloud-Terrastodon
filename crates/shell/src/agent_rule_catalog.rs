use crate::AgentBuiltInRule;
use crate::AgentCommandRule;
use crate::AgentRuleDefinition;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::AgentRuleRevision;
use crate::AgentRuleState;
use cloud_terrastodon_auth_types::AgentDefaultRules;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;

/// Owns rule IDs, revision history, and decisions saved in the approval store.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub(crate) struct AgentRuleCatalog {
    records: Vec<AgentRuleRecord>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_and_revised_built_ins_wait_for_review() -> Result<()> {
        let mut catalog = AgentRuleCatalog {
            records: Vec::new(),
        };
        catalog.reconcile_shipped(AgentBuiltInRule::SHIPPED)?;
        assert!(
            catalog
                .records()
                .iter()
                .all(|record| record.active().is_none())
        );
        let rule = AgentBuiltInRule::AzureExplicitIdentity;
        let id = rule.id().parse()?;
        catalog.review(&id, 1, true)?;
        catalog.reconcile_shipped([(rule, 2)])?;
        let record = catalog
            .records()
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(record.current.state, AgentRuleState::DisabledAwaitingReview);
        assert_eq!(record.active().unwrap().revision, 1);
        assert!(catalog.review(&id, 1, false).is_err());
        catalog.review(&id, 2, true)?;
        catalog.reconcile_shipped([(rule, 2)])?;
        let record = catalog
            .records()
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(record.active().unwrap().revision, 2);
        assert!(record.previous.is_none());
        Ok(())
    }
}

impl AgentRuleCatalog {
    pub(crate) fn migrate(
        legacy: Vec<AgentCommandRule>,
        defaults: AgentDefaultRules,
    ) -> Result<Self> {
        let mut catalog = Self {
            records: Vec::new(),
        };
        for rule in AgentBuiltInRule::BASELINE {
            catalog.records.push(AgentRuleRecord {
                id: rule.id().parse()?,
                current: AgentRuleRevision {
                    revision: 1,
                    definition: AgentRuleDefinition::BuiltIn(rule),
                    state: if rule.enabled(defaults) {
                        AgentRuleState::Enabled
                    } else {
                        AgentRuleState::Disabled
                    },
                    diagnostic: None,
                },
                previous: None,
            });
        }
        let mut unique: Vec<AgentCommandRule> = Vec::new();
        for rule in legacy {
            if let Some(previous) = unique
                .iter_mut()
                .find(|previous| previous.matches_pattern(&rule))
            {
                *previous = rule;
            } else {
                unique.push(rule);
            }
        }
        for (index, rule) in unique.into_iter().enumerate() {
            catalog.records.push(AgentRuleRecord {
                id: format!("legacy-command-{}", index + 1).parse()?,
                current: AgentRuleRevision {
                    revision: 1,
                    definition: AgentRuleDefinition::Command(rule),
                    state: AgentRuleState::Enabled,
                    diagnostic: None,
                },
                previous: None,
            });
        }
        Ok(catalog)
    }

    pub(crate) fn records(&self) -> &[AgentRuleRecord] {
        &self.records
    }

    pub(crate) fn validate(&mut self) -> Result<()> {
        let mut ids = HashSet::new();
        for record in &mut self.records {
            ensure!(
                ids.insert(record.id.clone()),
                "duplicate rule ID {}",
                record.id
            );
            record
                .validate()
                .wrap_err_with(|| format!("Validating rule {}", record.id))?;
        }
        Ok(())
    }

    pub(crate) fn reconcile_shipped(
        &mut self,
        shipped: impl IntoIterator<Item = (AgentBuiltInRule, u32)>,
    ) -> Result<()> {
        for (rule, revision) in shipped {
            let id: AgentRuleId = rule.id().parse()?;
            let definition = AgentRuleDefinition::BuiltIn(rule);
            if let Some(existing) = self.records.iter_mut().find(|record| record.id == id) {
                if revision > existing.current.revision {
                    existing.replace(revision, definition);
                } else if revision == existing.current.revision {
                    ensure!(
                        existing.current.definition == definition,
                        "the shipped definition for {id} changed without a new revision"
                    );
                }
            } else {
                self.records.push(AgentRuleRecord {
                    id,
                    current: AgentRuleRevision {
                        revision,
                        definition,
                        state: AgentRuleState::DisabledAwaitingReview,
                        diagnostic: None,
                    },
                    previous: None,
                });
            }
        }
        Ok(())
    }

    /// Save a proposal. An explicit human enable action can review it in the same transaction.
    pub(crate) fn save_command(
        &mut self,
        id: Option<&AgentRuleId>,
        rule: AgentCommandRule,
        enable: bool,
        origin: ExecutionOrigin,
    ) -> Result<AgentRuleRecord> {
        if let Some(id) = id {
            id.require_user_id()?;
        }
        let mut matching = self.records.iter_mut().filter(|record| {
            if let Some(id) = id {
                return &record.id == id;
            }
            [&record.current, record.active().unwrap_or(&record.current)]
                .into_iter()
                .any(|revision| matches!(&revision.definition, AgentRuleDefinition::Command(previous) if previous.matches_pattern(&rule)))
        });
        let existing = matching.next();
        ensure!(
            matching.next().is_none(),
            "several rules match these arguments; specify the rule ID"
        );
        if let Some(existing) = existing {
            let AgentRuleDefinition::Command(previous) = &existing.current.definition else {
                return Err(eyre!("rule {} is a built-in", existing.id));
            };
            ensure!(
                previous.command() == rule.command()
                    || (origin == ExecutionOrigin::User && existing.current.diagnostic.is_some()),
                "rule {} belongs to a different command",
                existing.id,
            );
            if !previous.matches_pattern(&rule) || previous.action() != rule.action() {
                let revision = existing.current.revision.checked_add(1).ok_or_else(|| {
                    eyre!("rule {} has exhausted its revision numbers", existing.id)
                })?;
                existing.replace(revision, AgentRuleDefinition::Command(rule));
            }
            if enable {
                existing.review(existing.current.revision, true)?;
            }
            return Ok(existing.clone());
        }
        let id = id.cloned().unwrap_or_else(AgentRuleId::generated);
        ensure!(
            self.records.iter().all(|record| record.id != id),
            "rule ID {id} already exists"
        );
        let record = AgentRuleRecord {
            id,
            current: AgentRuleRevision {
                revision: 1,
                definition: AgentRuleDefinition::Command(rule),
                state: if enable {
                    AgentRuleState::Enabled
                } else {
                    AgentRuleState::DisabledAwaitingReview
                },
                diagnostic: None,
            },
            previous: None,
        };
        self.records.push(record.clone());
        Ok(record)
    }

    pub(crate) fn review(&mut self, id: &AgentRuleId, revision: u32, enabled: bool) -> Result<()> {
        self.records
            .iter_mut()
            .find(|record| &record.id == id)
            .ok_or_else(|| eyre!("unknown rule ID {id}"))?
            .review(revision, enabled)
    }
}
