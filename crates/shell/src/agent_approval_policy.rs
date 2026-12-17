use crate::AgentApprovalEntry;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use crate::AgentCommandRuleEvaluation;
use crate::AgentModelDefaults;
use crate::AgentRuleRecord;
use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;
use teamy_cancellation::CancellationToken;

/// Approval overrides and active `ct` shell rules shared by the CLI and GUI.
/// Active turns take a snapshot; decision history lives separately in
/// [`cloud_terrastodon_execution::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub struct AgentApprovalPolicy {
    #[facet(default)]
    rules: BTreeMap<String, AgentApprovalRule>,
    #[facet(default)]
    pub settings: AgentChatSettings,
    /// Saved per-model context window and tool-result sharing defaults.
    #[facet(default, skip_serializing_if = BTreeMap::is_empty)]
    pub model_defaults: BTreeMap<String, AgentModelDefaults>,
    /// Missing in a fresh policy; populated with shipped `built-in:` shell rules on reconciliation.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) catalog: Option<AgentRuleCatalog>,
    /// Turn-local settings. Never persist a chat's read grant to the global policy.
    #[facet(skip)]
    pub chat_profile: Option<crate::CommandProfileId>,
    #[facet(skip)]
    pub reads_until: Option<Timestamp>,
    // Cached active `ct` shell rules rebuilt from enabled catalog revisions.
    #[facet(skip)]
    active_shell_rules: Vec<ShellRuleEntry>,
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

    /// The saved defaults for `model`, or empty defaults when none are configured.
    pub fn model_defaults(&self, model: &str) -> AgentModelDefaults {
        self.model_defaults.get(model).copied().unwrap_or_default()
    }

    /// Save or clear the defaults for `model`.
    pub fn set_model_defaults(&mut self, model: &str, mut defaults: AgentModelDefaults) {
        defaults.context_tokens = defaults.context_tokens.filter(|&tokens| tokens > 0);
        if defaults.is_empty() {
            self.model_defaults.remove(model);
        } else {
            self.model_defaults.insert(model.to_owned(), defaults);
        }
    }

    /// Active `ct` shell rules (shipped built-ins + enabled user rules).
    pub fn shell_rules(&self) -> &[ShellRuleEntry] {
        &self.active_shell_rules
    }

    pub fn rule_records(&self) -> &[AgentRuleRecord] {
        self.catalog.as_ref().map_or(&[], AgentRuleCatalog::records)
    }

    /// Construct an executable [`ShellRuleEngine`] from all active rules in this policy.
    /// When the catalog has not been reconciled yet (e.g. `AgentApprovalPolicy::default()`),
    /// falls back to the shipped `built-in:` `ct` shell rules plus any in-memory rules.
    pub fn shell_rule_engine(&self) -> Result<ShellRuleEngine> {
        if self.catalog.is_some() {
            return Ok(ShellRuleEngine::new(self.active_shell_rules.clone()));
        }
        let mut rules = ShellRuleEngine::with_shipped_built_ins()?.rules().to_vec();
        rules.extend(self.active_shell_rules.iter().cloned());
        Ok(ShellRuleEngine::new(rules))
    }

    pub(crate) fn reconcile_rules(&mut self, legacy_lines: Vec<String>) -> Result<()> {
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
            slot @ None => slot.insert(AgentRuleCatalog::migrate(legacy_lines)?),
        };
        catalog.validate()?;
        catalog.reconcile_shipped(ShellRuleExpression::shipped_built_ins()?)?;
        self.refresh_rules();
        Ok(())
    }

    pub(crate) fn refresh_rules(&mut self) {
        let Some(catalog) = &self.catalog else {
            return;
        };
        self.active_shell_rules = catalog.active_shell_rules();
    }

    #[cfg(test)]
    pub(crate) fn add_shell_rule(
        &mut self,
        id: &str,
        expression: ShellRuleExpression,
    ) -> Result<()> {
        let id: crate::AgentRuleId = id.parse()?;
        if let Some(existing) = self
            .active_shell_rules
            .iter_mut()
            .find(|entry| entry.id == id)
        {
            existing.expression = expression;
        } else {
            self.active_shell_rules
                .push(ShellRuleEntry { id, expression });
        }
        Ok(())
    }

    /// Evaluate a parsed stage against active `ct` shell rules and command defaults.
    pub(crate) fn evaluate_stage(
        &self,
        command: Option<&AgentShellCommand>,
        stage: &AgentShellStage,
    ) -> Result<AgentCommandRuleEvaluation> {
        self.evaluate_stage_with_log(
            command,
            stage,
            &OperationAuthorizationScopeContext::default(),
            None,
            Timestamp::now(),
        )
    }

    /// Evaluate a parsed stage against active `ct` shell rules, an optional
    /// event-sourced [`OperationAuthorizationDecisionLog`], and command defaults.
    ///
    /// Decision log inspection is read-only and does not consume permit uses.
    pub(crate) fn evaluate_stage_with_log(
        &self,
        command: Option<&AgentShellCommand>,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
    ) -> Result<AgentCommandRuleEvaluation> {
        // Never inherit grants for a built-in that used the same spelling.
        let fallback_rule = command.map_or(AgentApprovalRule::Ask, |command| {
            self.rules
                .get(command.name.as_str())
                .copied()
                .unwrap_or_else(|| AgentApprovalTarget::command_default(command))
        });
        let request = stage.to_decision_request(ExecutionOrigin::Agent, scope_context.clone());
        let engine = self.shell_rule_engine();
        if !engine
            .as_ref()
            .is_ok_and(|e| AgentRuleCatalog::baseline_valid(e.rules()))
            || fallback_rule == AgentApprovalRule::Deny
        {
            return Ok(AgentCommandRuleEvaluation {
                fallback_rule,
                configured_rule: AgentApprovalRule::Deny,
                effective_rule: AgentApprovalRule::Deny,
                matched_rule_ids: Vec::new(),
                decision_reason: Some(format!("{} is denied by command gate", stage.command)),
                last_granted_at: None,
                stale_permit: None,
                matched_permit: None,
                matched_permit_uses: None,
            });
        }

        let engine = engine?;
        let decision = futures::executor::block_on(
            CancellationToken::new()
                .with_async_scope(async |scope| engine.evaluate_at(&request, now, &scope).await),
        )?;

        let logged = decision_log
            .map(|log| log.inspect_at(&request, now))
            .transpose()?;
        let decision = match &logged {
            Some(deny @ OperationAuthorizationDecision::Deny(_)) => deny.clone(),
            // Let the logged-permit branch account for uses only when the grant
            // covers every capability requested by the reviewed open.
            Some(OperationAuthorizationDecision::Permit(p))
                if !request.resources.is_empty()
                    && matches!(decision, OperationAuthorizationDecision::Ask(_))
                    && request.resource_ask(&p.resource_grants).is_none() =>
            {
                OperationAuthorizationDecision::Abstain
            }
            _ => decision,
        };
        // A profile fills an implicit Ask only. An explicit Ask, a stale
        // snapshot, an interactive command or a denial still needs review.
        let mut profile_reason = None;
        if matches!(decision, OperationAuthorizationDecision::Abstain)
            && fallback_rule == AgentApprovalRule::Ask
            && !self.settings.force_approval
            && !self.rules.contains_key(&stage.command)
            && command.is_some_and(|cmd| !cmd.requires_interactive_approval())
            && let Some(id) = &self.chat_profile
            && let Some(mut profile) = crate::CommandProfile::resolve_built_in(id)?
        {
            if id.as_str() == crate::CommandProfileId::BUILT_IN_MANUAL
                && self.reads_until.is_some_and(|end| now < end)
                && stage.subspace_snapshot().has_effects()
            {
                profile.read_only_subspaces_permitted = true;
            }
            let grant = futures::executor::block_on(CancellationToken::new().with_async_scope(
                async |scope| {
                    profile
                        .evaluate_at(&request, &[], None, false, now, &scope)
                        .await
                },
            ))?;
            if let OperationAuthorizationDecision::Permit(permit) = grant {
                profile_reason = permit.note.or(permit.rule_id);
            }
        }

        let mut last_granted_at = None;
        let mut stale_permit = None;
        let mut matched_permit = None;
        let mut matched_permit_uses = None;

        let (configured_rule, matched_rule_ids, decision_reason) = match decision {
            OperationAuthorizationDecision::Deny(deny) => (
                AgentApprovalRule::Deny,
                deny.rule_id.into_iter().collect(),
                Some(deny.reason),
            ),
            OperationAuthorizationDecision::Permit(permit) => {
                let ids = permit.rule_id.clone().into_iter().collect();
                let note = permit.note.clone();
                matched_permit = Some(*permit);
                (AgentApprovalRule::Allow, ids, note)
            }
            OperationAuthorizationDecision::Ask(ask) => {
                last_granted_at = ask.last_granted_at;
                stale_permit = ask.stale_permit;
                (AgentApprovalRule::Ask, Vec::new(), ask.reason)
            }
            OperationAuthorizationDecision::Abstain => {
                if let (Some(log), Some(logged)) = (decision_log, logged) {
                    match logged {
                        OperationAuthorizationDecision::Deny(deny) => (
                            AgentApprovalRule::Deny,
                            deny.rule_id.into_iter().collect(),
                            Some(deny.reason),
                        ),
                        OperationAuthorizationDecision::Permit(permit) => {
                            let uses = log.usage_count(permit.permit_id)?;
                            last_granted_at = Some(permit.granted_at);
                            let note = permit.note.clone();
                            matched_permit = Some(*permit);
                            matched_permit_uses = Some(uses);
                            (AgentApprovalRule::Allow, Vec::new(), note)
                        }
                        OperationAuthorizationDecision::Ask(ask) => {
                            last_granted_at = ask.last_granted_at;
                            stale_permit = ask.stale_permit;
                            let rule = if stale_permit.is_some()
                                && fallback_rule == AgentApprovalRule::Allow
                            {
                                AgentApprovalRule::Ask
                            } else {
                                fallback_rule
                            };
                            (rule, Vec::new(), ask.reason)
                        }
                        OperationAuthorizationDecision::Abstain => {
                            (fallback_rule, Vec::new(), None)
                        }
                    }
                } else {
                    (fallback_rule, Vec::new(), None)
                }
            }
        };

        // Let the normal dispatch path issue a single-use permit bound to
        // these arguments and this action tree. The profile isn't a saved rule.
        let (configured_rule, decision_reason) = if configured_rule == AgentApprovalRule::Ask
            && stale_permit.is_none()
            && profile_reason.is_some()
        {
            (AgentApprovalRule::Allow, profile_reason)
        } else {
            (configured_rule, decision_reason)
        };
        Ok(AgentCommandRuleEvaluation {
            fallback_rule,
            configured_rule,
            effective_rule: command.map_or_else(
                || self.settings.effective_rule(configured_rule),
                |cmd| self.effective_command_rule(cmd, configured_rule),
            ),
            matched_rule_ids,
            decision_reason,
            last_granted_at,
            stale_permit,
            matched_permit,
            matched_permit_uses,
        })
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
    use crate::ShellRuleExpression;
    use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;

    #[test]
    fn chat_reads_require_the_callers_chat_even_under_core() -> Result<()> {
        let caller = crate::AgentChatThreadId::new();
        let other = crate::AgentChatThreadId::new();
        let scope =
            OperationAuthorizationScopeContext::default().with_thread_id(caller.to_string());
        let policy = AgentApprovalPolicy {
            chat_profile: Some(crate::CommandProfileId::built_in_read_only_core()),
            ..Default::default()
        };
        for (command, expected) in [
            (
                format!("agent chat show {caller}"),
                AgentApprovalRule::Allow,
            ),
            (format!("agent chat show {other}"), AgentApprovalRule::Deny),
            ("agent chat list".into(), AgentApprovalRule::Deny),
            (
                format!("agent chat draft list {caller}"),
                AgentApprovalRule::Deny,
            ),
        ] {
            let expr: CloudTerrastodonShellExpression = command.parse()?;
            let stage = expr.single_stage()?;
            assert_eq!(
                stage
                    .evaluate_with_log(&policy, &scope, None, Timestamp::now())?
                    .evaluation
                    .effective_rule,
                expected,
                "{command} {:?}",
                stage.canonical_arguments
            );
        }
        Ok(())
    }
    #[test]
    fn chat_profile_checks_effects_expiry_and_explicit_gates() -> Result<()> {
        let read: CloudTerrastodonShellExpression =
            "az rg list --tenant personal --account personal".parse()?;
        let stage = read.single_stage()?;
        let mut policy = AgentApprovalPolicy::default();
        let now = Timestamp::now();
        let evaluate = |p: &AgentApprovalPolicy, time| -> Result<_> {
            Ok(stage
                .evaluate_with_log(p, &Default::default(), None, time)?
                .evaluation
                .effective_rule)
        };
        assert_eq!(evaluate(&policy, now)?, AgentApprovalRule::Ask);
        policy.chat_profile = Some(crate::CommandProfileId::built_in_read_only_core());
        assert_eq!(evaluate(&policy, now)?, AgentApprovalRule::Allow);
        policy.chat_profile = Some(crate::CommandProfileId::manual());
        policy.reads_until = Some(now);
        assert_eq!(evaluate(&policy, now)?, AgentApprovalRule::Ask);
        let before = now - std::time::Duration::from_secs(1);
        assert_eq!(evaluate(&policy, before)?, AgentApprovalRule::Allow);
        let missing: CloudTerrastodonShellExpression = "azure resource-group list".parse()?;
        assert_eq!(
            missing
                .single_stage()?
                .evaluate_with_log(&policy, &Default::default(), None, before)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );
        let write: CloudTerrastodonShellExpression = "azure dev-ops rest --org example --tenant personal --account personal --method POST --url https://dev.azure.com/example/_apis/projects".parse()?;
        assert_ne!(
            write
                .single_stage()?
                .evaluate_with_log(&policy, &Default::default(), None, before)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Allow
        );
        policy.set(&stage.command.parse()?, AgentApprovalRule::Deny);
        assert_eq!(evaluate(&policy, before)?, AgentApprovalRule::Deny);
        Ok(())
    }

    #[test]
    fn account_sign_in_requires_confirmation_even_with_a_saved_permit() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "account login azure personal --source azure-cli --reauthenticate".parse()?;
        let stage = expression.single_stage()?;
        let mut policy = AgentApprovalPolicy::default();
        policy.add_shell_rule("permit-login", stage.exact_permit_rule()?)?;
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
    fn as_formatting_is_permitted_without_a_token_ceiling_and_asks_with_one() -> Result<()> {
        let policy = AgentApprovalPolicy::default();
        for command in [
            "as json",
            "render text",
            "display facet",
            "format tree",
            "to rich",
            "into text",
        ] {
            let expression: CloudTerrastodonShellExpression = command.parse()?;
            let evaluation = expression.single_stage()?.evaluate(&policy)?.evaluation;
            assert_eq!(
                evaluation.effective_rule,
                AgentApprovalRule::Allow,
                "{command}"
            );
            assert_eq!(
                evaluation.matched_rule_ids,
                [ShellRuleExpression::BUILT_IN_AS_WITHOUT_MAX_TOKENS_ID],
                "{command}"
            );
        }

        for command in ["as --max-tokens 100000", "as json --max-tokens 100000"] {
            let expression: CloudTerrastodonShellExpression = command.parse()?;
            assert_eq!(
                expression
                    .single_stage()?
                    .evaluate(&policy)?
                    .evaluation
                    .effective_rule,
                AgentApprovalRule::Ask,
                "{command}"
            );
        }

        let expression: CloudTerrastodonShellExpression = "as text --max-tokens 50000".parse()?;
        let stage = expression.single_stage()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: stage.operation_name.clone(),
                granted_at: Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent),
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: stage.subspace_snapshot(),
                rule_id: None,
                note: None,
            },
        ))?;
        let evaluation = stage.evaluate_with_log(
            &policy,
            &OperationAuthorizationScopeContext::default(),
            Some(&log),
            Timestamp::now(),
        )?;
        assert_eq!(
            evaluation.evaluation.effective_rule,
            AgentApprovalRule::Allow
        );
        Ok(())
    }

    #[test]
    fn exact_shell_rules_match_structurally_equivalent_typed_values() -> Result<()> {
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
            let mut policy = policy.clone();
            policy.add_shell_rule("exact-permit", permit)?;

            let expression: CloudTerrastodonShellExpression = equivalent.parse()?;
            let evaluation = &expression.single_stage()?.evaluate(&policy)?.evaluation;
            assert_eq!(evaluation.effective_rule, AgentApprovalRule::Allow);
            assert_eq!(evaluation.matched_rule_ids, ["exact-permit"]);

            let expression: CloudTerrastodonShellExpression = different.parse()?;
            let evaluation = &expression.single_stage()?.evaluate(&policy)?.evaluation;
            assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);
            assert!(evaluation.matched_rule_ids.is_empty());
        }
        Ok(())
    }

    #[test]
    fn varying_saved_rule_only_relaxes_checked_arguments() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        policy.set(&"select".parse()?, AgentApprovalRule::Ask);
        let original: CloudTerrastodonShellExpression =
            "select --no-parallel --throttle-limit 2 name".parse()?;
        let stage = original.single_stage()?;
        let rule = ShellRuleExpression::for_varying_arguments(
            &stage.operation_name,
            stage.canonical_arguments.as_ref().unwrap(),
            &["throttle_limit".into()],
        )?;
        policy.add_shell_rule("vary-throttle", rule)?;
        for (command, expected) in [
            (
                "select --no-parallel --throttle-limit 3 name",
                AgentApprovalRule::Allow,
            ),
            (
                "select --no-parallel --throttle-limit 3 location",
                AgentApprovalRule::Ask,
            ),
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
    fn exact_shell_rules_preserve_positional_order_and_use_typed_values() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        policy.set(&"select".parse()?, AgentApprovalRule::Ask);
        let original: CloudTerrastodonShellExpression =
            "select --throttle-limit 02 --no-parallel name location".parse()?;
        policy.add_shell_rule(
            "exact-select",
            original.single_stage()?.exact_permit_rule()?,
        )?;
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
    fn built_in_explicit_identity_rules_deny_omitted_azure_selectors_and_deny_overrides_permit()
    -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        let missing_tenant: CloudTerrastodonShellExpression =
            "az rg list --account personal".parse()?;
        let eval = missing_tenant.single_stage()?.evaluate(&policy)?.evaluation;
        assert_eq!(eval.effective_rule, AgentApprovalRule::Deny);
        assert_eq!(
            eval.matched_rule_ids,
            [ShellRuleExpression::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID]
        );
        assert!(
            eval.decision_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("--tenant"))
        );

        let complete: CloudTerrastodonShellExpression =
            "az rg list --tenant personal --account personal".parse()?;
        let permit = complete.single_stage()?.exact_permit_rule()?;
        policy.add_shell_rule("permit-personal", permit)?;
        assert_eq!(
            complete
                .single_stage()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Allow
        );

        policy.settings.force_approval = true;
        assert_eq!(
            complete
                .single_stage()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Ask
        );

        let deny = ShellRuleExpression::for_operation_decision(
            &complete.single_stage()?.operation_name,
            None,
            AgentApprovalRule::Deny,
        )?;
        policy.add_shell_rule("deny-rg", deny)?;
        assert_eq!(
            complete
                .single_stage()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );
        Ok(())
    }
}
