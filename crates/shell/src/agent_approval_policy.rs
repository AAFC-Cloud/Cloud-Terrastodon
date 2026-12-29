use crate::AgentApprovalRule;
use crate::AgentChatSettings;
use crate::AgentCommandRuleEvaluation;
use crate::AgentModelDefaults;
use crate::AgentRuleRecord;
use crate::AgentShellStage;
use crate::CommandProfile;
use crate::CommandProfileId;
use crate::RuleHistory;
use crate::RuleVerdict;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;
use teamy_cancellation::CancellationToken;

/// Profiles and active `ct` shell rules shared by the CLI and GUI.
/// Active turns take a snapshot; decision history lives separately in
/// [`cloud_terrastodon_execution::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub struct AgentApprovalPolicy {
    #[facet(default)]
    pub settings: AgentChatSettings,
    /// Saved per-model context window and tool-result sharing defaults.
    #[facet(default, skip_serializing_if = BTreeMap::is_empty)]
    pub model_defaults: BTreeMap<String, AgentModelDefaults>,
    /// The original catalogue remains the named default profile on disk.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) catalog: Option<AgentRuleCatalog>,
    #[facet(default, skip_serializing_if = BTreeMap::is_empty)]
    profiles: BTreeMap<String, AgentRuleCatalog>,
    #[facet(default = CommandProfileId::base())]
    active_profile: CommandProfileId,
    #[facet(skip)]
    active_shell_rules: Vec<ShellRuleEntry>,
}

impl AgentApprovalPolicy {
    pub fn active_profile_id(&self) -> &CommandProfileId {
        &self.active_profile
    }

    pub fn profile_ids(&self) -> Result<Vec<CommandProfileId>> {
        let mut ids = vec![CommandProfileId::base()];
        for name in self.profiles.keys() {
            let id = CommandProfileId::new(name)?;
            id.require_named()?;
            ensure!(id != CommandProfileId::base(), "Duplicate default profile");
            ids.push(id);
        }
        Ok(ids)
    }

    pub fn resolve_id<'a>(&'a self, id: &'a CommandProfileId) -> &'a CommandProfileId {
        if id.follows_active() {
            &self.active_profile
        } else {
            id
        }
    }

    fn catalog_for(&self, id: &CommandProfileId) -> Result<&AgentRuleCatalog> {
        let id = self.resolve_id(id);
        if *id == CommandProfileId::base() {
            self.catalog.as_ref()
        } else {
            self.profiles.get(id.as_str())
        }
        .ok_or_else(|| eyre!("Unknown rule profile {id}"))
    }

    pub(crate) fn catalog_mut(&mut self, id: &CommandProfileId) -> Result<&mut AgentRuleCatalog> {
        let id = self.resolve_id(id).clone();
        if id == CommandProfileId::base() {
            self.catalog.as_mut()
        } else {
            self.profiles.get_mut(id.as_str())
        }
        .ok_or_else(|| eyre!("Unknown rule profile {id}"))
    }

    pub fn profile_records(&self, id: &CommandProfileId) -> Result<&[AgentRuleRecord]> {
        Ok(self.catalog_for(id)?.records())
    }

    pub fn profile(&self, id: &CommandProfileId) -> Result<CommandProfile> {
        let id = self.resolve_id(id).clone();
        if id == self.active_profile {
            return Ok(CommandProfile {
                id,
                rules: self.shell_rule_engine()?.rules().to_vec(),
            });
        }
        let catalog = self.catalog_for(&id)?;
        Ok(CommandProfile {
            id,
            rules: catalog.active_shell_rules(),
        })
    }

    pub(crate) fn create_profile(
        &mut self,
        id: CommandProfileId,
        from: Option<&CommandProfileId>,
    ) -> Result<()> {
        id.require_named()?;
        ensure!(
            id != CommandProfileId::base() && !self.profiles.contains_key(id.as_str()),
            "Rule profile {id} already exists"
        );
        let catalog = match from {
            Some(source) => self.catalog_for(source)?.clone(),
            None => AgentRuleCatalog::fresh()?,
        };
        self.profiles.insert(id.to_string(), catalog);
        Ok(())
    }

    /// Select for this snapshot only. Only the store's explicit activation
    /// operation persists a change to the default for other sessions.
    pub fn select_profile(&mut self, id: &CommandProfileId) -> Result<()> {
        if id.follows_active() || id == &self.active_profile {
            return Ok(());
        }
        self.catalog_for(id)?;
        self.active_profile = id.clone();
        self.refresh_rules()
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
        // A pristine in-memory policy has no catalogue until the store reconciles it.
        match self.catalog_for(&self.active_profile) {
            Ok(catalog) => catalog.records(),
            Err(_) => &[],
        }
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

    pub(crate) fn reconcile_rules(&mut self) -> Result<()> {
        if self.active_profile.follows_active() {
            self.active_profile = CommandProfileId::base();
        }
        if self.catalog.is_none() {
            self.catalog = Some(AgentRuleCatalog::fresh()?);
        }
        let shipped = ShellRuleExpression::shipped_built_ins()?;
        for id in self.profile_ids()? {
            let catalog = self.catalog_mut(&id)?;
            catalog.validate()?;
            catalog.reconcile_shipped(shipped.clone())?;
        }
        self.refresh_rules()
    }

    pub(crate) fn refresh_rules(&mut self) -> Result<()> {
        let catalog = self.catalog_for(&self.active_profile)?;
        let active = catalog.active_shell_rules();
        ensure!(
            AgentRuleCatalog::baseline_valid(&active),
            "Missing mandatory authorization rules"
        );
        self.active_shell_rules = active;
        Ok(())
    }

    /// Require a disclosure permit for every contributing stage. Admission
    /// grants in the decision log cannot authorize disclosure. A denial wins
    /// even when another stage has no applicable rule.
    pub fn disclosure_for<'a>(
        &self,
        stages: impl IntoIterator<Item = &'a AgentShellStage>,
        scope: &OperationAuthorizationScopeContext,
    ) -> Result<AgentApprovalRule> {
        self.disclosure_with_history(stages, scope, None)
    }

    pub(crate) fn disclosure_with_history<'a>(
        &self,
        stages: impl IntoIterator<Item = &'a AgentShellStage>,
        scope: &OperationAuthorizationScopeContext,
        history: Option<&RuleHistory>,
    ) -> Result<AgentApprovalRule> {
        let stages: Vec<&AgentShellStage> = stages
            .into_iter()
            .filter(|stage| stage.will_execute)
            .collect();
        let requests: Vec<(AuthorizationDecisionRequest, bool)> = stages
            .iter()
            .map(|stage| {
                let request = stage.to_decision_request(ExecutionOrigin::Agent, scope.clone());
                let disclosure = OperationExecutionResultDisclosureAuthorizationDecisionRequest::from_execution_request(
                    request,
                    ResultDisclosureOutcomeKind::Output,
                    Some(stage.invocation.clone()),
                    stages.len(),
                    false,
                    None,
                );
                (
                    AuthorizationDecisionRequest::result_disclosure(disclosure),
                    stage.needs_pipeline_input,
                )
            })
            .collect();
        self.disclosure_requests_with_history(&requests, history)
    }

    /// Evaluate unified profile rules against explicit `ResultDisclosure` requests
    /// (including 0-stage `PrepareError` requests) with fail-closed `Ask` fallback.
    pub(crate) fn disclosure_requests_with_history(
        &self,
        requests: &[(AuthorizationDecisionRequest, bool)],
        history: Option<&RuleHistory>,
    ) -> Result<AgentApprovalRule> {
        let engine = self.shell_rule_engine()?;
        let mut permitted = false;
        let mut ask = false;
        let now = Timestamp::now();
        for (request, needs_pipeline_input) in requests {
            let (result, trace) = futures::executor::block_on(ShellRuleEngine::explain_audited(
                CancellationToken::new().with_async_scope(async |cancel| {
                    engine.evaluate_rules(request, now, &cancel).await
                }),
            ));
            let rule = match result? {
                OperationAuthorizationDecision::Deny(_) => AgentApprovalRule::Deny,
                OperationAuthorizationDecision::Permit(_)
                    if !*needs_pipeline_input && !request.has_hidden_inputs() =>
                {
                    AgentApprovalRule::Allow
                }
                _ => AgentApprovalRule::Ask,
            };
            if let Some(history) = history {
                history.record_audited(
                    request,
                    self.active_profile_id(),
                    RuleVerdict::from(rule),
                    trace,
                    crate::RuleCheckMode::Disclosure,
                );
            }
            match rule {
                AgentApprovalRule::Deny => return Ok(rule),
                AgentApprovalRule::Allow => permitted = true,
                AgentApprovalRule::Ask => ask = true,
            }
        }
        Ok(if permitted && !ask {
            AgentApprovalRule::Allow
        } else {
            AgentApprovalRule::Ask
        })
    }

    /// Include a proposal in this evaluation only. Preserve the catalog and every
    /// currently active veto when considering an additional rule.
    pub fn with_proposed_rule(mut self, rule: ShellRuleExpression) -> Result<Self> {
        let id = (1u64..)
            .map(|n| format!("proposal-{n}"))
            .find(|name| {
                !self
                    .active_shell_rules
                    .iter()
                    .any(|r| r.id.as_str() == name)
            })
            .ok_or_else(|| eyre::eyre!("No proposal ID available"))?;
        self.active_shell_rules.push(ShellRuleEntry {
            revision: None,
            id: id.parse()?,
            expression: rule,
        });
        Ok(self)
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
            existing.revision = None;
        } else {
            self.active_shell_rules.push(ShellRuleEntry {
                id,
                expression,
                revision: None,
            });
        }
        Ok(())
    }

    /// Preview the rule decision and any recorded authorization. A live
    /// permit is only consumed when the command is dispatched.
    pub(crate) fn evaluate_stage_with_log(
        &self,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
        history: Option<&RuleHistory>,
    ) -> Result<AgentCommandRuleEvaluation> {
        let fallback_rule = AgentApprovalRule::Ask;
        let request = stage.to_decision_request(ExecutionOrigin::Agent, scope_context.clone());
        let tagged = AuthorizationDecisionRequest::execution(request.clone());
        let engine = self
            .shell_rule_engine()
            .wrap_err("Loading agent approval rules")?;
        if !AgentRuleCatalog::baseline_valid(engine.rules()) {
            if let Some(history) = history {
                history.record(&tagged, self.active_profile_id(), RuleVerdict::Deny, vec![]);
            }
            return Ok(AgentCommandRuleEvaluation {
                requires_confirmation: false,
                fallback_rule,
                configured_rule: AgentApprovalRule::Deny,
                effective_rule: AgentApprovalRule::Deny,
                matched_rule_ids: Vec::new(),
                denial_rule: None,
                decision_reason: Some("Missing mandatory authorization rules".into()),
                last_granted_at: None,
                stale_permit: None,
                matched_permit: None,
                matched_permit_uses: None,
            });
        }

        let (decision, trace) = futures::executor::block_on(ShellRuleEngine::explain_audited(
            CancellationToken::new()
                .with_async_scope(async |scope| engine.evaluate_rules(&tagged, now, &scope).await),
        ));
        let decision = decision?;

        let (decision, unmatched) =
            match ShellRuleEngine::resolve(&request, now, decision_log, false, decision)? {
                std::ops::ControlFlow::Break(result) => (result, None),
                std::ops::ControlFlow::Continue(details) => {
                    (OperationAuthorizationDecision::Abstain, details)
                }
            };
        let mut last_granted_at = None;
        let mut stale_permit = None;
        let mut matched_permit = None;
        let mut matched_permit_uses = None;

        let requires_confirmation = matches!(&decision, OperationAuthorizationDecision::Ask(ask) if ask.requires_confirmation);
        let (configured_rule, matched_rule_ids, decision_reason) = match decision {
            OperationAuthorizationDecision::Deny(deny) => {
                let diagnostic = deny.format_diagnostic();
                (
                    AgentApprovalRule::Deny,
                    deny.rule_id.into_iter().collect(),
                    Some(diagnostic),
                )
            }
            OperationAuthorizationDecision::Permit(permit) => {
                if permit.rule_id.is_none()
                    && let Some(log) = decision_log
                {
                    last_granted_at = Some(permit.granted_at);
                    matched_permit_uses = Some(log.usage_count(permit.permit_id)?);
                }
                let ids: Vec<_> = permit.rule_id.clone().into_iter().collect();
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
                let previous = unmatched.unwrap_or_default();
                last_granted_at = previous.last_granted_at;
                (fallback_rule, Vec::new(), previous.reason)
            }
        };

        let contributions = &trace.contributions;
        let decision_reason = if contributions.len() > 1
            || !contributions.is_empty() && matched_rule_ids.is_empty()
        {
            Some(format!(
                "{} · {}",
                decision_reason.as_deref().unwrap_or("Rule contributions"),
                contributions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        } else {
            decision_reason
        };
        if let Some(history) = history {
            history.record_audited(
                &tagged,
                self.active_profile_id(),
                RuleVerdict::from(configured_rule),
                trace,
                crate::RuleCheckMode::AdmissionInspect,
            );
        }
        let denial_rule = if configured_rule == AgentApprovalRule::Deny {
            engine
                .rules()
                .iter()
                .find(|entry| matched_rule_ids.iter().any(|id| id == entry.id.as_str()))
                .map(crate::RuleRevisionRef::from)
        } else {
            None
        };
        Ok(AgentCommandRuleEvaluation {
            denial_rule,
            requires_confirmation,
            fallback_rule,
            configured_rule,
            effective_rule: configured_rule,
            matched_rule_ids,
            decision_reason,
            last_granted_at,
            stale_permit,
            matched_permit,
            matched_permit_uses,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellRuleExpression;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;

    #[test]
    fn chat_reads_require_the_callers_chat_even_under_a_read_permit() -> Result<()> {
        let caller = crate::AgentChatThreadId::new();
        let other = crate::AgentChatThreadId::new();
        let scope =
            OperationAuthorizationScopeContext::default().with_thread_id(caller.to_string());
        let mut policy = AgentApprovalPolicy::default();
        policy.add_shell_rule(
            "reads",
            "if { $request.read_only | is true } { permit }".parse()?,
        )?;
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
    fn fresh_profiles_ask_for_reads_pure_commands_and_writes() -> Result<()> {
        let policy = AgentApprovalPolicy::default();
        for command in [
            "echo hello",
            "as json",
            "az rg list --tenant personal --account personal",
            "info hello",
        ] {
            let expression = command.parse::<CloudTerrastodonShellExpression>()?;
            let stage = expression.single_stage()?;
            assert_eq!(
                stage.evaluate(&policy)?.evaluation.effective_rule,
                AgentApprovalRule::Ask,
                "{command}"
            );
        }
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
        assert_eq!(evaluation.configured_rule, AgentApprovalRule::Ask);
        assert_eq!(evaluation.effective_rule, AgentApprovalRule::Ask);
        policy.add_shell_rule(
            "deny-login",
            stage.exact_shell_rule(AgentApprovalRule::Deny)?,
        )?;
        assert_eq!(
            stage.evaluate(&policy)?.evaluation.effective_rule,
            AgentApprovalRule::Deny
        );
        assert!(expression.review_read_only().is_err());
        Ok(())
    }

    #[test]
    fn exact_shell_rules_match_structurally_equivalent_typed_values() -> Result<()> {
        let policy = AgentApprovalPolicy::default();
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
    fn saved_agent_denial_groups_and_expiry() -> Result<()> {
        let reviewed: CloudTerrastodonShellExpression =
            "az rg list --tenant personal --account work".parse()?;
        let request = reviewed
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, Default::default());
        let groups = vec![vec!["tenant".into()], vec!["account".into()]];
        for (groups, until, expected) in [
            (
                groups.clone(),
                Some(Timestamp::MAX),
                [true, true, true, false],
            ),
            (groups, Some(Timestamp::UNIX_EPOCH), [false; 4]),
            (
                vec![vec!["tenant".into(), "account".into()]],
                Some(Timestamp::MAX),
                [true, false, false, false],
            ),
        ] {
            let expression = ShellRuleExpression::for_agent_denial_groups(
                &request,
                &groups,
                false,
                until,
                Some("Restricted account"),
            )?;
            let dir = tempfile::tempdir()?;
            let store = crate::AgentApprovalStore::new(dir.path().into());
            let policy = store.enable_shell_rules(vec![expression])?;
            for (args, denied) in [
                "--tenant personal --account work",
                "--tenant personal --account other",
                "--tenant other --account work",
                "--tenant other --account other",
            ]
            .into_iter()
            .zip(expected)
            {
                let call: CloudTerrastodonShellExpression = format!("az rg list {args}").parse()?;
                assert_eq!(
                    call.single_stage()?
                        .evaluate(&policy)?
                        .evaluation
                        .effective_rule
                        == AgentApprovalRule::Deny,
                    denied,
                    "{args}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn saved_agent_denial_matches_only_selected_arguments() -> Result<()> {
        use cloud_terrastodon_execution::OperationAuthorizationPolicy;
        let dir = tempfile::tempdir()?;
        let store = crate::AgentApprovalStore::new(dir.path().into());
        let reviewed: CloudTerrastodonShellExpression =
            "az rg list --tenant personal --account work".parse()?;
        let request = reviewed
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, Default::default());
        let fields = ["tenant".to_owned()];
        assert!(ShellRuleExpression::for_agent_denial(&request, &[], true).is_err());
        assert!(
            ShellRuleExpression::for_agent_denial(&request, &["unknown".into()], true).is_err()
        );
        let rule = ShellRuleExpression::for_agent_denial(&request, &fields, false)?;
        assert!(!rule.as_str().contains("work"));
        let changed: CloudTerrastodonShellExpression =
            "az rg list --tenant personal --account personal".parse()?;
        let other: CloudTerrastodonShellExpression =
            "az rg list --tenant work --account personal".parse()?;
        let another: CloudTerrastodonShellExpression =
            "az subscription list --tenant personal --account personal".parse()?;
        store.enable_shell_rules(vec![changed.single_stage()?.exact_permit_rule()?, rule])?;
        let policy = store.load()?;
        let evaluate = |expr: &CloudTerrastodonShellExpression| -> Result<_> {
            Ok(expr
                .single_stage()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule)
        };
        assert_eq!(evaluate(&changed)?, AgentApprovalRule::Deny);
        assert_ne!(evaluate(&other)?, AgentApprovalRule::Deny);
        assert_ne!(evaluate(&another)?, AgentApprovalRule::Deny);
        let policy = store.enable_shell_rules(vec![ShellRuleExpression::for_agent_denial(
            &request, &fields, true,
        )?])?;
        assert_eq!(
            another
                .single_stage()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Deny
        );
        let human = reviewed
            .single_stage()?
            .to_decision_request(ExecutionOrigin::User, Default::default());
        assert!(!matches!(
            futures::executor::block_on(policy.shell_rule_engine()?.inspect(&human))?,
            OperationAuthorizationDecision::Deny(_)
        ));
        Ok(())
    }

    #[test]
    fn devops_identity_requires_account_and_accepts_explicit_pat_instead_of_tenant() -> Result<()> {
        let policy = AgentApprovalPolicy::default();
        for (args, expected) in [
            (
                "--account fixture --auth-source pat",
                AgentApprovalRule::Ask,
            ),
            ("--account fixture --tenant fixture", AgentApprovalRule::Ask),
            ("--account fixture", AgentApprovalRule::Deny),
            (
                "--account fixture --auth-source azure-cli",
                AgentApprovalRule::Deny,
            ),
            ("--auth-source pat", AgentApprovalRule::Deny),
        ] {
            let source = format!("azdo group list --org example --project Example {args}");
            let expression: CloudTerrastodonShellExpression = source.parse()?;
            let stage = expression.single_stage()?;
            assert_eq!(
                stage.evaluate(&policy)?.evaluation.effective_rule,
                expected,
                "{source}"
            );
        }
        let source = "azdo group list --org example --project Example";
        let mut stage = source
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .clone();
        for arguments in [
            facet_value::value!({ "account": "fixture" }),
            facet_value::value!({ "auth_source": "pat" }),
            facet_value::value!({ "account": "fixture", "auth_source": null }),
        ] {
            stage.canonical_arguments =
                Some(cloud_terrastodon_execution::CanonicalOperationArguments::new(arguments));
            assert_eq!(
                stage.evaluate(&policy)?.evaluation.effective_rule,
                AgentApprovalRule::Deny
            );
        }
        Ok(())
    }

    #[test]
    fn explicit_identity_rules_apply_to_multiple_matching_shapes() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        policy.reconcile_rules()?;
        for (source, rule) in [
            (
                "az rg list",
                ShellRuleExpression::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID,
            ),
            (
                "azdo group list --org example --project Example",
                ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID,
            ),
        ] {
            let mut stage = source
                .parse::<CloudTerrastodonShellExpression>()?
                .single_stage()?
                .clone();
            stage.argument_shapes.extend_from_within(..);
            let decision = stage.evaluate(&policy)?.evaluation;
            assert_eq!(decision.effective_rule, AgentApprovalRule::Deny);
            assert_eq!(decision.matched_rule_ids, [rule]);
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

        policy.add_shell_rule("review", "require-review".parse()?)?;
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
