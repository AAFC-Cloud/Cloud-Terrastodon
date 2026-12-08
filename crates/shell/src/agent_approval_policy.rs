use crate::AgentApprovalEntry;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentBuiltInRule;
use crate::AgentChatSettings;
use crate::AgentCommandRule;
use crate::AgentCommandRuleEvaluation;
use crate::AgentRuleDefinition;
use crate::AgentRuleRecord;
use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_auth_types::AgentDefaultRules;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeMap;

/// Approval overrides shared by the CLI and GUI. Active turns take a snapshot.
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub struct AgentApprovalPolicy {
    #[facet(default)]
    rules: BTreeMap<String, AgentApprovalRule>,
    #[facet(default)]
    pub settings: AgentChatSettings,
    /// Missing in a legacy policy. The store migrates the fixed baseline once.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) catalog: Option<AgentRuleCatalog>,
    // Rebuilt from the enabled revisions so invocation matching has typed arguments.
    #[facet(skip)]
    command_rules: Vec<AgentCommandRule>,
}

impl AgentApprovalPolicy {
    /// The rule applied to this gate during the turn.
    pub fn rule(&self, target: &AgentApprovalTarget) -> AgentApprovalRule {
        let configured = self.configured_rule(target);
        if let AgentApprovalTarget::Command(name) = target
            && let Ok(command) = AgentShellCommand::resolve(name)
        {
            return self.effective_command_rule(command, configured);
        }
        self.settings.effective_rule(configured)
    }

    /// The saved rule or its built-in default.
    pub fn configured_rule(&self, target: &AgentApprovalTarget) -> AgentApprovalRule {
        self.rules
            .get(target.name())
            .copied()
            .unwrap_or_else(|| target.default_rule())
    }

    pub fn set(&mut self, target: &AgentApprovalTarget, rule: AgentApprovalRule) {
        self.rules.insert(target.name().to_owned(), rule);
    }

    pub fn command_rules(&self) -> &[AgentCommandRule] {
        &self.command_rules
    }

    pub fn rule_records(&self) -> &[AgentRuleRecord] {
        self.catalog.as_ref().map_or(&[], AgentRuleCatalog::records)
    }

    pub(crate) fn reconcile_rules(&mut self, legacy: Vec<AgentCommandRule>) -> Result<()> {
        // A former canonical name can become an alias when a command moves.
        let aliases = self
            .rules
            .keys()
            .filter_map(|name| {
                let target = name.parse::<AgentApprovalTarget>().ok()?;
                (target.name() != name).then(|| (name.clone(), target.name().to_owned()))
            })
            .collect::<Vec<_>>();
        for (alias, canonical) in aliases {
            if let Some(rule) = self.rules.remove(&alias) {
                self.rules.entry(canonical).or_insert(rule);
            }
        }
        let catalog = match &mut self.catalog {
            Some(catalog) => catalog,
            slot @ None => slot.insert(AgentRuleCatalog::migrate(
                legacy,
                self.settings.default_rules,
            )?),
        };
        catalog.validate()?;
        catalog.reconcile_shipped(AgentBuiltInRule::SHIPPED)?;
        self.refresh_rules();
        Ok(())
    }

    pub(crate) fn refresh_rules(&mut self) {
        let Some(catalog) = &self.catalog else {
            return;
        };
        self.command_rules.clear();
        let mut defaults = AgentDefaultRules {
            azure_explicit_identity: false,
            azure_devops_explicit_identity: false,
        };
        for revision in catalog.records().iter().filter_map(AgentRuleRecord::active) {
            match &revision.definition {
                AgentRuleDefinition::Command(rule) => self.command_rules.push(rule.clone()),
                AgentRuleDefinition::BuiltIn(rule) => rule.enable(&mut defaults),
            }
        }
        self.settings.default_rules = defaults;
    }

    #[cfg(test)]
    pub(crate) fn add_command_rule(&mut self, rule: AgentCommandRule) {
        if let Some(previous) = self
            .command_rules
            .iter_mut()
            .find(|previous| previous.matches_pattern(&rule))
        {
            *previous = rule;
        } else {
            self.command_rules.push(rule);
        }
    }

    /// Explain named conditions when only a command and its named arguments are known.
    pub fn evaluate_command(
        &self,
        command: &AgentShellCommand,
        arguments: &BTreeMap<String, String>,
    ) -> AgentCommandRuleEvaluation {
        self.evaluate_invocation(command, arguments, None)
    }

    /// A matching deny takes precedence. Otherwise exact invocations rank first,
    /// followed by the most specific named conditions, with an ask winning ties.
    pub(crate) fn evaluate_invocation(
        &self,
        command: &AgentShellCommand,
        arguments: &BTreeMap<String, String>,
        stage: Option<&AgentShellStage>,
    ) -> AgentCommandRuleEvaluation {
        let fallback_rule = self
            .rules
            .get(command.name.as_str())
            .copied()
            .unwrap_or_else(|| AgentApprovalTarget::command_default(command));
        let (matched_rules, near_matches): (Vec<_>, Vec<_>) = self
            .command_rules
            .iter()
            .filter(|rule| rule.command() == command.name)
            .cloned()
            .partition(|rule| rule.matches_arguments(command, arguments, stage));
        let configured_rule = if fallback_rule == AgentApprovalRule::Deny
            || matched_rules
                .iter()
                .any(|rule| rule.action() == AgentApprovalRule::Deny)
        {
            AgentApprovalRule::Deny
        } else {
            matched_rules
                .iter()
                .max_by_key(|rule| {
                    (
                        rule.exact_arguments().is_some(),
                        rule.arguments().len(),
                        rule.action() == AgentApprovalRule::Ask,
                    )
                })
                .map_or(fallback_rule, AgentCommandRule::action)
        };
        AgentCommandRuleEvaluation {
            fallback_rule,
            configured_rule,
            effective_rule: self.effective_command_rule(command, configured_rule),
            matched_rules,
            near_matches,
        }
    }

    fn effective_command_rule(
        &self,
        command: &AgentShellCommand,
        configured: AgentApprovalRule,
    ) -> AgentApprovalRule {
        if command.requires_interactive_approval() && configured == AgentApprovalRule::Allow {
            AgentApprovalRule::Ask
        } else {
            self.settings.effective_rule(configured)
        }
    }

    /// Compute every current decision, including rules with no saved override.
    pub fn entries(&self) -> Result<Vec<AgentApprovalEntry>> {
        let commands = AgentShellCommand::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?;
        Ok([
            AgentApprovalTarget::ShellTool,
            AgentApprovalTarget::ToolResult,
        ]
        .into_iter()
        .chain(
            commands
                .iter()
                .map(|command| AgentApprovalTarget::Command(command.name.clone())),
        )
        .map(|target| AgentApprovalEntry {
            rule: self.rule(&target),
            target,
        })
        .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;

    #[test]
    fn account_sign_in_requires_confirmation_even_with_a_saved_permit() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "account login azure personal --source azure-cli --reauthenticate".parse()?;
        let stage = expression.single_stage()?;
        let mut policy = AgentApprovalPolicy::default();
        policy.add_command_rule(stage.exact_permit_rule()?);
        let evaluation = stage.evaluate(&policy)?.evaluation;
        assert_eq!(evaluation.configured_rule, AgentApprovalRule::Allow);
        assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);
        policy.set(&"account login azure".parse()?, AgentApprovalRule::Deny);
        assert_eq!(
            stage.evaluate(&policy)?.evaluation.effective_rule,
            AgentApprovalRule::Deny
        );
        assert!(expression.review_read_only().is_err());
        Ok(())
    }

    #[test]
    fn exact_permits_include_positionals_and_reject_additional_arguments() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        policy.set(&"echo".parse()?, AgentApprovalRule::Ask);
        for (original, equivalent, different) in [
            (
                r#"echo "first | second""#,
                "echo 'first | second'",
                "echo different",
            ),
            (
                "az rg list --account personal --tenant personal",
                "azure resource-group list --tenant=personal --account personal",
                "az rg list --account personal --tenant personal --auth-source browser",
            ),
        ] {
            let expression: CloudTerrastodonShellExpression = original.parse()?;
            let permit = expression.single_stage()?.exact_permit_rule()?;
            policy.add_command_rule(permit.clone());

            let expression: CloudTerrastodonShellExpression = equivalent.parse()?;
            let evaluation = &expression.single_stage()?.evaluate(&policy)?.evaluation;
            assert_eq!(evaluation.effective_rule, AgentApprovalRule::Allow);
            assert_eq!(evaluation.matched_rules, [permit.clone()]);

            let expression: CloudTerrastodonShellExpression = different.parse()?;
            let evaluation = &expression.single_stage()?.evaluate(&policy)?.evaluation;
            assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);
            assert_eq!(evaluation.near_matches, [permit]);
        }
        Ok(())
    }

    #[test]
    fn exact_rules_preserve_positional_order_and_use_typed_values() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        policy.set(&"select".parse()?, AgentApprovalRule::Ask);
        let original: CloudTerrastodonShellExpression =
            "select --throttle-limit 02 --no-parallel name location".parse()?;
        policy.add_command_rule(original.single_stage()?.exact_permit_rule()?);
        for (command, expected) in [
            (
                "select --no-parallel --throttle-limit=2 name location",
                AgentApprovalRule::Allow,
            ),
            (
                "select --no-parallel --throttle-limit=2 location name",
                AgentApprovalRule::Ask,
            ),
            ("select --no-parallel name location", AgentApprovalRule::Ask),
        ] {
            let expression: CloudTerrastodonShellExpression = command.parse()?;
            assert_eq!(
                expression
                    .single_stage()?
                    .evaluate(&policy)?
                    .evaluation
                    .effective_rule,
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn evaluates_conjunctions_and_explains_rules_for_the_same_command() -> Result<()> {
        let command = AgentShellCommand::resolve("azure resource-group list")?;
        let personal = BTreeMap::from([
            ("account".to_owned(), "personal".to_owned()),
            ("tenant".to_owned(), "personal".to_owned()),
        ]);
        let mut policy = AgentApprovalPolicy::default();
        let permit =
            AgentCommandRule::new(&command.name, personal.clone(), AgentApprovalRule::Allow)?;
        policy.add_command_rule(permit.clone());
        let other = AgentCommandRule::new("echo", BTreeMap::new(), AgentApprovalRule::Deny)?;
        policy.add_command_rule(other);

        let mut different_tenant = personal.clone();
        different_tenant.insert("tenant".to_owned(), "work".to_owned());
        let evaluation = policy.evaluate_command(command, &different_tenant);
        assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);
        assert!(evaluation.matched_rules.is_empty());
        assert_eq!(evaluation.near_matches, [permit.clone()]);

        let ask = AgentCommandRule::new(&command.name, BTreeMap::new(), AgentApprovalRule::Ask)?;
        policy.add_command_rule(ask.clone());
        let evaluation = policy.evaluate_command(command, &personal);
        assert_eq!(evaluation.effective_rule, AgentApprovalRule::Allow);
        assert_eq!(evaluation.matched_rules, [permit.clone(), ask]);
        assert!(evaluation.near_matches.is_empty());

        policy.settings.force_approval = true;
        let evaluation = policy.evaluate_command(command, &personal);
        assert_eq!(evaluation.configured_rule, AgentApprovalRule::Allow);
        assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);

        let deny = AgentCommandRule::new(
            &command.name,
            BTreeMap::from([("tenant".to_owned(), "personal".to_owned())]),
            AgentApprovalRule::Deny,
        )?;
        policy.add_command_rule(deny);
        assert_eq!(
            policy.evaluate_command(command, &personal).effective_rule,
            AgentApprovalRule::Deny
        );
        Ok(())
    }
}
