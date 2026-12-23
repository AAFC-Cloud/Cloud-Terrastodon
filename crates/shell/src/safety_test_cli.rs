use crate::AgentApprovalStore;
use crate::CloudTerrastodonShellExpression;
use crate::CommandProfileId;
use crate::RuleTestResult;
use crate::RuleVerdict;
use crate::ShellVariables;
use crate::shell_children::ShellChildren;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;

/// Test execution and disclosure rules without running the specified commands.
#[derive(Debug, Facet)]
pub struct SafetyTestArgs {
    /// Quoted command or pipeline. Omit when piping commands into `safety test`.
    #[facet(figue::positional)]
    pub expression: Option<String>,
    /// Profile to simulate. Defaults to this notebook, chat or shell's current profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Require this execution verdict for every tested stage, before the Ask fallback.
    #[facet(figue::named)]
    pub execute: Option<RuleVerdict>,
    /// Require this disclosure verdict for every tested stage, before the Ask fallback.
    #[facet(figue::named)]
    pub disclose: Option<RuleVerdict>,
    /// Show each revision's match, including disabled rules and proposals awaiting review.
    #[facet(figue::named, default)]
    pub explain: bool,
}

impl SafetyTestArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
        variables: Option<&ShellVariables>,
        children: ShellChildren,
    ) -> Result<CliOutput> {
        let mut stages = match (children, self.expression) {
            (ShellChildren::Test(stages), None) => stages,
            (ShellChildren::Leaf, Some(expression)) => expression
                .parse::<CloudTerrastodonShellExpression>()?
                .review_stages(variables)?,
            _ => {
                bail!("Pipe a command into safety test or supply one quoted expression");
            }
        };
        stages.retain(|stage| stage.will_execute && !stage.is_caller_transition());
        ensure!(!stages.is_empty(), "No commands to test");
        let id = self
            .profile
            .or_else(|| variables.map(|v| v.rule_profile.clone()))
            .unwrap_or_default();
        let policy = rule_store.load()?;
        let profile = policy.profile(&id)?;
        let now = Timestamp::now();
        let mut results = Vec::with_capacity(stages.len());
        let stage_count = stages.len();
        for stage in stages {
            executor.cancellation().bail_if_cancelled()?;
            let caller = stage.effective_caller(executor);
            let origin = caller.origin();
            let mut request = stage.to_decision_request(origin, executor.scope_context().clone());
            request.caller = Some(caller);
            let exec_request = AuthorizationDecisionRequest::execution(request.clone());
            let disclosure_request = AuthorizationDecisionRequest::result_disclosure(
                OperationExecutionResultDisclosureAuthorizationDecisionRequest::from_execution_request(
                    request,
                    ResultDisclosureOutcomeKind::Output,
                    Some(stage.invocation.clone()),
                    stage_count,
                    false,
                    None,
                ),
            );
            let execute = RuleVerdict::from(
                profile
                    .verdict(&exec_request, now, executor.cancellation())
                    .await?,
            );
            let disclose = RuleVerdict::from(
                profile
                    .verdict(&disclosure_request, now, executor.cancellation())
                    .await?,
            );
            for (gate, expected, actual) in [
                ("execution", self.execute, execute),
                ("disclosure", self.disclose, disclose),
            ] {
                if let Some(expected) = expected {
                    ensure!(
                        actual == expected,
                        "Profile {} for {} expected {gate} {}, got {}",
                        profile.id,
                        stage.command,
                        expected.label(),
                        actual.label()
                    );
                }
            }
            results.push(RuleTestResult {
                profile: profile.id.clone(),
                command: stage.command,
                origin,
                execute,
                disclose,
                effective_execute: execute.effective(),
                effective_disclose: disclose.effective(),
                rules: if self.explain {
                    Some(
                        policy
                            .preview_rules(&profile.id, &exec_request, now, executor.cancellation())
                            .await?,
                    )
                } else {
                    None
                },
            });
        }
        Ok(CliOutput::facet(results))
    }
}
cloud_terrastodon_registry::register_thing!(SafetyTestArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyTestArgs, effects = [Read]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression as Expression;
    use crate::CommandProfilePolicy;
    use crate::shell_variable_access::ShellVariableAccess;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn simulate_other_profile_without_preparing_prefix_or_changing_authority() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let restricted = CommandProfileId::new("restricted")?;
        store.create_profile(restricted.clone(), None)?;
        let blocked = crate::SafetyRuleTemplateArgs {
            template: crate::SafetyRuleTemplate::DenyAccount,
            account: Some("sample".parse()?),
            tenant: Some("synthetic".parse()?),
        };
        let deny = store.propose_rule(&restricted, None, blocked.expression()?, None)?;
        store.review_profile_rule(&restricted, &deny.id, 1, true)?;
        let allow_sample = CommandProfileId::new("local")?;
        store.create_profile(allow_sample.clone(), None)?;
        let template = crate::SafetyRuleTemplateArgs {
            template: crate::SafetyRuleTemplate::PermitAccount,
            ..blocked
        };
        let permit = store.propose_rule(&allow_sample, None, template.expression()?, None)?;
        store.review_profile_rule(&allow_sample, &permit.id, 1, true)?;
        let allow = store.enable_test_reads()?;
        let mut variables = ShellVariables::default();
        variables.rule_profile = restricted.clone();
        CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?, Arc::new(AnonymousAuthenticationProvider), scope,
            )
            .with_scope_context(OperationAuthorizationScopeContext::default()
                .with_notebook_id("synthetic")
                .with_cell_id("cell")
                .with_surface(ExpressionSurface::NotebookCell))
            .with_authorization_policy(Arc::new(CommandProfilePolicy::for_agent(
                &CommandProfileId::base(), &allow, OperationAuthorizationDecisionLog::in_memory(),
            )?));
            let run = async |source: &str| {
                source.parse::<Expression>()?
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?
                    .invoke_in(&executor, &store, ShellVariableAccess::ReadOnly(&variables), None, None)
                    .await
            };
            let command = "run-as agent { az rg list --tenant synthetic --account sample | safety test }";
            let output = run(command).await?;
            let rows = output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].origin, ExecutionOrigin::Agent);
            assert_eq!(rows[0].profile, restricted);
            assert_eq!(rows[0].execute, RuleVerdict::Deny);
            assert_eq!(rows[0].disclose, RuleVerdict::Deny);
            let quoted = run("safety test 'run-as agent { az rg list --tenant synthetic --account sample }'").await?;
            assert_eq!(quoted.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?, rows);
            let check = format!(r#"{command} | map {{ $_.execute | is deny && $_.disclose | is deny }} | assert "access denied""#);
            assert!(*run(&check).await?.peek_facet().unwrap().get::<bool>()?);
            assert!(run(&check.replace("disclose | is deny", "disclose | is permit")).await.is_err());
            let output = run("run-as agent { az rg list | safety test --profile default --execute deny --disclose abstain }").await?;
            let row = &output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?[0];
            assert_eq!(row.effective_execute, RuleVerdict::Deny);
            assert_eq!(row.effective_disclose, RuleVerdict::Ask);
            assert!(run("echo hello | safety test --execute deny").await.is_err());
            assert!(run("echo hello | safety test --profile missing").await.is_err());
            for (selector, target, expected) in [
                ("--tenant synthetic --account other", "restricted", "abstain"),
                ("--tenant other --account sample", "restricted", "abstain"),
                ("--tenant synthetic --account other", "local", "abstain"),
                ("--tenant other --account sample", "local", "abstain"),
                ("--tenant synthetic --account sample", "local", "permit"),
            ] {
                let test = format!("safety test --profile {target} --execute {expected} --disclose abstain");
                run(&format!("run-as agent {{ az rg list {selector} | {test} }}")).await?;
            }
            run("run-as agent { echo hello | safety test --profile default --execute permit }").await?;
            run("az rg list --tenant synthetic --account sample | safety test --profile local --execute abstain").await?;
            assert_eq!(store.load()?.active_profile_id(), &CommandProfileId::base());
            eyre::Ok(())
        }).await
    }

    #[tokio::test]
    async fn explain_help_shows_the_inactive_proposal_without_changing_the_verdict() -> Result<()> {
        use crate::AgentRuleState;
        use crate::SafetyRuleTemplate;
        use crate::SafetyRuleTemplateArgs;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile = CommandProfileId::base();
        let permit = store.propose_rule(
            &profile,
            None,
            SafetyRuleTemplateArgs {
                template: SafetyRuleTemplate::HumanReads,
                account: None,
                tenant: None,
            }
            .expression()?,
            None,
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let vars = ShellVariables::default();
                let inspect = async || {
                    let prepared = "help | safety test --explain"
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables_in(&executor, Some(&vars), true, &store)
                        .await?;
                    let output = prepared.invoke_with_rule_store(&executor, &store).await?;
                    let rows = output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
                    eyre::Ok(rows[0].clone())
                };
                let pending = inspect().await?;
                assert_eq!(pending.execute, RuleVerdict::Abstain);
                assert_eq!(pending.effective_execute, RuleVerdict::Ask);
                let rule = pending
                    .rules
                    .unwrap()
                    .into_iter()
                    .find(|r| r.id == permit.id)
                    .unwrap();
                assert_eq!(rule.state, AgentRuleState::DisabledAwaitingReview);
                assert_eq!(rule.verdict, Some(RuleVerdict::Permit));
                assert!(rule.matches());
                store.review_profile_rule(&profile, &permit.id, 1, true)?;
                store.propose_rule(
                    &profile,
                    Some(&permit.id),
                    "deny --reason test".parse()?,
                    None,
                )?;
                let edited = inspect().await?;
                assert_eq!(edited.execute, RuleVerdict::Permit);
                assert_eq!(edited.disclose, RuleVerdict::Abstain);
                let rows = edited
                    .rules
                    .unwrap()
                    .into_iter()
                    .filter(|r| r.id == permit.id)
                    .collect::<Vec<_>>();
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].state, AgentRuleState::DisabledAwaitingReview);
                assert_eq!(rows[0].verdict, Some(RuleVerdict::Deny));
                assert_eq!(rows[1].state, AgentRuleState::Enabled);
                assert_eq!(rows[1].verdict, Some(RuleVerdict::Permit));
                assert!(store.history().recent(None)?.is_empty());
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn profile_tests_skip_mutations_and_report_all_stages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let before = store.prompt_store().load()?;
        let profile = CommandProfileId::base();
        let rule = store.propose_rule(
            &profile,
            None,
            "if { $request | is ResultDisclosure } { require-review }".parse()?,
            None,
        )?;
        store.review_profile_rule(&profile, &rule.id, 1, true)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let vars = ShellVariables::default();
                let expression: Expression =
                    "agent prompt set changed | as text | safety test --execute abstain --disclose ask"
                        .parse()?;
                let prepared = expression
                    .prepare_notebook_with_variables_in(&executor, Some(&vars), true, &store)
                    .await?;
                assert_eq!(
                    prepared.stages().iter().filter(|s| s.will_execute).count(),
                    1
                );
                let output = prepared.invoke_with_rule_store(&executor, &store).await?;
                let results = output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
                assert_eq!(results.len(), 2);
                assert!(
                    results
                        .iter()
                        .all(|v| v.effective_execute == RuleVerdict::Ask
                            && v.effective_disclose == RuleVerdict::Ask)
                );
                for source in [
                    "safety test",
                    "agent prompt set changed | safety test 'echo other'",
                    "agent prompt set changed | safety test | safety test",
                    "agent prompt set changed | safety rule test -- 'echo other'",
                    "agent prompt set changed | safety preflight 'echo other'",
                    "agent prompt set changed | safety test --help",
                ] {
                    let reviewed = source.parse::<Expression>().and_then(|mut expr| expr.review_stages(Some(&vars)));
                    assert!(reviewed.is_err(), "ambiguous or missing test target accepted in {source}");
                }
                for (source, replacement) in [
                    ("agent prompt set changed | test", "| safety test"),
                    ("agent prompt set changed | test --profile default", "| safety test"),
                    ("auth preflight 'echo hi'", "safety preflight"),
                    ("agent rule list", "safety rule"),
                    ("agent profile list", "safety profile"),
                ] {
                    let error = source.parse::<Expression>().err().expect("the retired command must fail during parsing");
                    assert!(format!("{error:#}").contains(replacement), "{source}: {error:#}");
                }
                assert_eq!(store.prompt_store().load()?, before);
                eyre::Ok(())
            })
            .await
    }
}
