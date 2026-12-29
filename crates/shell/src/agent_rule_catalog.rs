use crate::AgentRuleDefinition;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::AgentRuleRevision;
use crate::AgentRuleState;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;

/// Owns active `ct` shell rule IDs, revision history, and review states saved in the approval store.
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub(crate) struct AgentRuleCatalog {
    records: Vec<AgentRuleRecord>,
    // The store upgrades mandatory rules in memory until the next edit saves
    // them. Keep the validated source of each replaced rule alive for that
    // interval so a new job can re-read the file without rebuilding its AST.
    // These strings are never active rules, review items, or persisted data.
    #[facet(skip)]
    superseded_sources: Vec<ShellRuleExpression>,
}

impl AgentRuleCatalog {
    pub(crate) fn mandatory(id: &str) -> bool {
        matches!(
            id,
            ShellRuleExpression::CHAT_SCOPE_ID
                | ShellRuleExpression::CONFIRMATION_ID
                | ShellRuleExpression::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID
                | ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID
        )
    }
    pub(crate) fn baseline_valid(rules: &[ShellRuleEntry]) -> bool {
        let shipped = match ShellRuleExpression::shipped_built_ins() {
            Ok(rules) => rules,
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Loading mandatory agent rules failed");
                return false;
            }
        };
        shipped
            .into_iter()
            .filter(|(id, ..)| Self::mandatory(id))
            .all(|(id, _, _, expression)| {
                rules
                    .iter()
                    .any(|r| r.id.as_str() == id && r.expression == expression)
            })
    }
    /// Initialize a new profile with only the mandatory baseline.
    pub(crate) fn fresh() -> Result<Self> {
        let mut catalog = Self::default();
        catalog.reconcile_shipped(ShellRuleExpression::shipped_built_ins()?)?;
        Ok(catalog)
    }

    pub(crate) fn records(&self) -> &[AgentRuleRecord] {
        &self.records
    }

    /// Collect all active, diagnostic-free `ct` shell rules in evaluation order
    /// (shipped `built-in:` rules first, then user rules).
    pub(crate) fn active_shell_rules(&self) -> Vec<ShellRuleEntry> {
        let mut built_ins = Vec::new();
        let mut user_rules = Vec::new();
        for record in &self.records {
            let Some(active) = record.active() else {
                continue;
            };
            let Some(expression) = active.definition.shell_expression() else {
                continue;
            };
            let entry = ShellRuleEntry {
                revision: Some(active.revision),
                id: record.id.clone(),
                expression: expression.clone(),
            };
            if record.id.as_str().starts_with("built-in:") {
                built_ins.push(entry);
            } else {
                user_rules.push(entry);
            }
        }
        built_ins.extend(user_rules);
        built_ins
    }

    pub(crate) fn validate(&mut self) -> Result<()> {
        // Retire the former default format permit and inert command-gate
        // migration notes. Reviewed shell rules and revisions remain intact.
        self.records.retain(|record| {
            record.id.as_str() != "built-in:as-without-max-tokens"
                && !matches!(
                    record.current.definition,
                    AgentRuleDefinition::Legacy { .. }
                )
        });
        let mut ids = HashSet::new();
        for record in &mut self.records {
            ensure!(
                ids.insert(record.id.clone()),
                "duplicate rule ID {}",
                record.id
            );
            record
                .current
                .definition
                .migrate_legacy_target()
                .wrap_err_with(|| format!("Migrating legacy target for rule {}", record.id))?;
            if let Some(previous) = &mut record.previous {
                previous
                    .definition
                    .migrate_legacy_target()
                    .wrap_err_with(|| {
                        format!(
                            "Migrating legacy target for previous revision of {}",
                            record.id
                        )
                    })?;
            }
            record
                .validate()
                .wrap_err_with(|| format!("Validating rule {}", record.id))?;
        }
        Ok(())
    }

    pub(crate) fn reconcile_shipped(
        &mut self,
        shipped: impl IntoIterator<Item = (&'static str, u32, &'static str, ShellRuleExpression)>,
    ) -> Result<()> {
        for (id_str, revision, description, expression) in shipped {
            let id: AgentRuleId = id_str.parse()?;
            let definition = AgentRuleDefinition::BuiltInShell {
                description: description.to_owned(),
                expression,
            };
            if let Some(existing) = self.records.iter_mut().find(|record| record.id == id) {
                if revision > existing.current.revision {
                    if Self::mandatory(id_str)
                        && let Some(source) = existing.current.definition.shell_expression()
                    {
                        self.superseded_sources.push(source.clone());
                    }
                    existing.replace(revision, definition);
                    if Self::mandatory(id_str) {
                        existing.review(revision, true)?;
                    }
                } else if Self::mandatory(id_str) {
                    ensure!(
                        revision == existing.current.revision
                            && existing.current.definition == definition
                            && existing.active() == Some(&existing.current),
                        "Invalid mandatory baseline {id}"
                    );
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
                        state: if Self::mandatory(id_str) {
                            AgentRuleState::Enabled
                        } else {
                            AgentRuleState::DisabledAwaitingReview
                        },
                        diagnostic: None,
                    },
                    previous: None,
                });
            }
        }
        Ok(())
    }

    /// Save a user `ct` shell rule proposal (or enable immediately when explicitly approved by the human).
    pub(crate) fn save_shell_rule(
        &mut self,
        id: Option<&AgentRuleId>,
        expression: ShellRuleExpression,
        description: Option<String>,
        enable: bool,
    ) -> Result<AgentRuleRecord> {
        if let Some(id) = id {
            id.require_user_id()?;
        }
        let definition = AgentRuleDefinition::Shell {
            target: None,
            description,
            expression: expression.clone(),
        };
        let existing = if let Some(id) = id {
            self.records.iter_mut().find(|record| &record.id == id)
        } else {
            self.records.iter_mut().find(|record| {
                record.current.definition.shell_expression() == Some(&expression)
                    && !record.id.as_str().starts_with("built-in:")
            })
        };

        if let Some(existing) = existing {
            ensure!(
                !existing.id.as_str().starts_with("built-in:"),
                "rule {} is a built-in",
                existing.id
            );
            if existing.current.definition != definition {
                let revision = existing.current.revision.checked_add(1).ok_or_else(|| {
                    eyre!("rule {} has exhausted its revision numbers", existing.id)
                })?;
                existing.replace(revision, definition);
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
                definition,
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

    pub(crate) fn remove_rule(
        &mut self,
        id: &AgentRuleId,
        revision: u32,
    ) -> Result<AgentRuleRecord> {
        id.require_user_id()?;
        let index = self
            .records
            .iter()
            .position(|r| &r.id == id)
            .ok_or_else(|| eyre!("unknown rule ID {id}"))?;
        let record = &self.records[index];
        ensure!(
            record.current.revision == revision,
            "Rule {id} changed. Reload before deleting"
        );
        ensure!(
            record.can_delete(),
            "Only disabled user or legacy rules can be deleted"
        );
        Ok(self.records.remove(index))
    }

    pub(crate) fn review(&mut self, id: &AgentRuleId, revision: u32, enabled: bool) -> Result<()> {
        ensure!(
            enabled || !Self::mandatory(id.as_str()),
            "Mandatory rules cannot be disabled"
        );
        self.records
            .iter_mut()
            .find(|record| &record.id == id)
            .ok_or_else(|| eyre!("unknown rule ID {id}"))?
            .review(revision, enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_profiles_upgrade_identity_and_confirmation_rules() -> Result<()> {
        use crate::AgentApprovalPolicy;
        use crate::AgentApprovalStore;

        let shipped = ShellRuleExpression::shipped_built_ins()?;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        {
            let mut catalog = AgentRuleCatalog::default();
            for (id, _, description, expression) in &shipped {
                if *id == ShellRuleExpression::CONFIRMATION_ID {
                    let current = crate::AgentShellCommand::resolve("safety rule add")?
                        .canonical_operation_name();
                    let prior = expression.as_str().replace(
                        &current,
                        "cloud_terrastodon_shell::agent_rule_add_cli::AgentRuleAddArgs",
                    );
                    assert_ne!(prior, expression.as_str());
                    catalog.reconcile_shipped([(*id, 1, *description, prior.parse()?)])?;
                } else if *id == ShellRuleExpression::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID
                    || *id == ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID
                {
                    let old = expression
                        .as_str()
                        .replace("count | is >= 1", "count | is 1")
                        .parse()?;
                    catalog.reconcile_shipped([(*id, 1, *description, old)])?;
                }
            }
            assert!(!AgentRuleCatalog::baseline_valid(
                &catalog.active_shell_rules()
            ));
            let mut prior = AgentApprovalPolicy::default();
            prior.catalog = Some(catalog);
            std::fs::write(
                dir.path().join("approvals.json"),
                facet_json::to_string(&prior)?,
            )?;
        }
        let loaded = store.load()?;
        assert!(AgentRuleCatalog::baseline_valid(loaded.shell_rules()));
        assert_eq!(loaded.rule_records(), store.load()?.rule_records());
        store.update_settings(|settings| settings.max_result_tokens = 128)?;
        let saved = std::fs::read_to_string(dir.path().join("approvals.json"))?;
        assert!(!saved.contains("count | is 1"));
        assert!(!saved.contains("AgentRuleAddArgs"));
        assert!(saved.contains("SafetyRuleAddArgs"));
        assert_eq!(loaded.rule_records(), store.load()?.rule_records());
        Ok(())
    }

    #[test]
    fn mandatory_upgrades_activate_while_optional_rules_wait_for_review() -> Result<()> {
        let mut catalog = AgentRuleCatalog::default();
        let shipped = ShellRuleExpression::shipped_built_ins()?;
        catalog.reconcile_shipped(shipped.clone())?;
        assert!(
            catalog
                .records()
                .iter()
                .all(|record| record.active().is_some()
                    == AgentRuleCatalog::mandatory(record.id.as_str()))
        );

        assert!(AgentRuleCatalog::baseline_valid(
            &catalog.active_shell_rules()
        ));
        let (mandatory, version, description, expression) = shipped[0].clone();
        catalog.records[0].current.state = AgentRuleState::Disabled;
        assert!(!AgentRuleCatalog::baseline_valid(
            &catalog.active_shell_rules()
        ));
        catalog.reconcile_shipped([(mandatory, version + 1, description, expression)])?;
        assert_eq!(catalog.records[0].active().unwrap().revision, version + 1);
        let id_str = "built-in:optional";
        let desc = "Optional";
        let expr: ShellRuleExpression = "require-review".parse()?;
        catalog.reconcile_shipped([(id_str, 1, desc, expr.clone())])?;
        let id: AgentRuleId = id_str.parse()?;
        catalog.review(&id, 1, true)?;
        let revised_expr: ShellRuleExpression =
            r#"if { $request.origin | is '"agent"' } { deny --reason "v2" }"#.parse()?;
        catalog.reconcile_shipped([(id_str, 2, desc, revised_expr.clone())])?;
        let record = catalog
            .records()
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(record.current.state, AgentRuleState::DisabledAwaitingReview);
        assert_eq!(record.active().unwrap().revision, 1);
        assert!(catalog.review(&id, 1, false).is_err());

        catalog.review(&id, 2, true)?;
        catalog.reconcile_shipped([(id_str, 2, desc, revised_expr)])?;
        let record = catalog
            .records()
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(record.active().unwrap().revision, 2);
        assert!(record.previous.is_none());
        let _ = expr;
        Ok(())
    }
}
