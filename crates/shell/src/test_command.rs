use crate::AgentApprovalStore;
use crate::CommandProfileId;
use crate::RulePhase;
use crate::RuleTestResult;
use crate::RuleVerdict;
use crate::ShellVariables;
use crate::shell_children::ShellChildren;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;

/// Inspect the two permission decisions for the preceding pipeline without running it.
#[derive(Facet)]
pub struct TestCommand {
    /// Profile to simulate. Defaults to this notebook, chat or shell's current profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Require this execution verdict for every tested stage, before the Ask fallback.
    #[facet(figue::named)]
    pub execute: Option<RuleVerdict>,
    /// Require this disclosure verdict for every tested stage, before the Ask fallback.
    #[facet(figue::named)]
    pub disclose: Option<RuleVerdict>,
}

impl TestCommand {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
        variables: Option<&ShellVariables>,
        children: ShellChildren,
    ) -> Result<CliOutput> {
        let ShellChildren::Test(stages) = children else {
            bail!("Pipe a command into test");
        };
        let id = self
            .profile
            .or_else(|| variables.map(|v| v.rule_profile.clone()))
            .unwrap_or_default();
        let profile = rule_store.load()?.profile(&id)?;
        let now = Timestamp::now();
        let mut results = Vec::with_capacity(stages.len());
        for stage in stages {
            executor.cancellation().bail_if_cancelled()?;
            let caller = stage.effective_caller(executor);
            let origin = caller.origin();
            let mut request = stage.to_decision_request(origin, executor.scope_context().clone());
            request.caller = Some(caller);
            let execute = RuleVerdict::from(
                profile
                    .verdict(RulePhase::Admission, &request, now, executor.cancellation())
                    .await?,
            );
            let disclose = RuleVerdict::from(
                profile
                    .verdict(
                        RulePhase::Disclosure,
                        &request,
                        now,
                        executor.cancellation(),
                    )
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
            });
        }
        Ok(CliOutput::facet(results))
    }
}
cloud_terrastodon_registry::register_agent_command!(TestCommand, ask_by_default: true, effects = [Read]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression as Expression;
    use crate::CommandProfilePolicy;
    use crate::RuleTarget;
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
        let blocked = crate::AgentRuleTemplateArgs {
            template: crate::AgentRuleTemplate::DenyAccount,
            account: Some("sample".parse()?),
            tenant: Some("synthetic".parse()?),
        };
        let deny = store.propose_rule(
            &restricted,
            None,
            RuleTarget::Both,
            blocked.expression()?,
            None,
        )?;
        store.review_profile_rule(&restricted, &deny.id, 1, true)?;
        let allow_sample = CommandProfileId::new("local")?;
        store.create_profile(allow_sample.clone(), None)?;
        let template = crate::AgentRuleTemplateArgs {
            template: crate::AgentRuleTemplate::PermitAccount,
            ..blocked
        };
        let permit = store.propose_rule(
            &allow_sample,
            None,
            RuleTarget::Execute,
            template.expression()?,
            None,
        )?;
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
            let command = "run-as agent { az rg list --tenant synthetic --account sample | test }";
            let output = run(command).await?;
            let rows = output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].origin, ExecutionOrigin::Agent);
            assert_eq!(rows[0].profile, restricted);
            assert_eq!(rows[0].execute, RuleVerdict::Deny);
            assert_eq!(rows[0].disclose, RuleVerdict::Deny);
            let check = format!(r#"{command} | map {{ $_.execute | is deny && $_.disclose | is deny }} | assert "access denied""#);
            assert!(*run(&check).await?.peek_facet().unwrap().get::<bool>()?);
            assert!(run(&check.replace("disclose | is deny", "disclose | is permit")).await.is_err());
            let output = run("run-as agent { az rg list | test --profile default --execute deny --disclose abstain }").await?;
            let row = &output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?[0];
            assert_eq!(row.effective_execute, RuleVerdict::Deny);
            assert_eq!(row.effective_disclose, RuleVerdict::Ask);
            assert!(run("echo hello | test --execute deny").await.is_err());
            assert!(run("echo hello | test --profile missing").await.is_err());
            for (selector, target, expected) in [
                ("--tenant synthetic --account other", "restricted", "abstain"),
                ("--tenant other --account sample", "restricted", "abstain"),
                ("--tenant synthetic --account other", "local", "abstain"),
                ("--tenant other --account sample", "local", "abstain"),
                ("--tenant synthetic --account sample", "local", "permit"),
            ] {
                let test = format!("test --profile {target} --execute {expected} --disclose abstain");
                run(&format!("run-as agent {{ az rg list {selector} | {test} }}")).await?;
            }
            run("run-as agent { echo hello | test --profile default --execute permit }").await?;
            run("az rg list --tenant synthetic --account sample | test --profile local --execute abstain").await?;
            assert_eq!(store.load()?.active_profile_id(), &CommandProfileId::base());
            eyre::Ok(())
        }).await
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
            RuleTarget::Disclose,
            "require-review".parse()?,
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
                    "agent prompt set changed | as text | test --execute abstain --disclose ask"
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
                assert_eq!(store.prompt_store().load()?, before);
                eyre::Ok(())
            })
            .await
    }
}
