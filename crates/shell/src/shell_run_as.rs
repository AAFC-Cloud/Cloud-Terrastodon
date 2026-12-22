use crate::AgentApprovalStore;
use crate::AgentCommandPolicy;
use crate::CommandProfileId;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExpressionSurface;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use eyre::Result;
use facet::Facet;
use std::sync::Arc;

/// A pipeline may opt into agent restrictions. It cannot acquire human authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ShellRunAs {
    Agent,
}

impl ShellRunAs {
    pub(crate) fn uses_notebook_policy(executor: &CloudTerrastodonExecutor) -> bool {
        executor.caller().notebook_id().is_some()
            && executor.scope_context().surface == Some(ExpressionSurface::NotebookCell)
            && executor.has_agent_profile()
    }

    /// Resolve the delegated caller without losing the authenticated notebook cell.
    pub fn caller(self, parent: &CallerPrincipal) -> CallerPrincipal {
        match parent {
            caller if !caller.is_human() => caller.clone(),
            CallerPrincipal::NotebookCell {
                notebook_id,
                cell_id,
                chat_id,
                ..
            } => CallerPrincipal::NotebookCell {
                notebook_id: notebook_id.clone(),
                cell_id: cell_id.clone(),
                origin: ExecutionOrigin::Agent,
                chat_id: chat_id.clone(),
            },
            _ => CallerPrincipal::AnonymousAgent,
        }
    }

    /// Clone the parent so the change cannot outlive this statement.
    pub(crate) fn scoped(
        self,
        parent: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
    ) -> Result<CloudTerrastodonExecutor> {
        let mut executor = parent.clone().with_caller(self.caller(parent.caller()));
        if parent.scope_context().surface == Some(ExpressionSurface::NotebookCell) {
            eyre::ensure!(
                Self::uses_notebook_policy(parent),
                "Missing notebook agent policy"
            );
        } else {
            let log = OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
            executor = executor.with_authorization_policy(Arc::new(AgentCommandPolicy::new(
                CommandProfileId::default(),
                store.clone(),
                log.for_job(parent.cancellation()),
            )));
        }
        Ok(executor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    fn deny_agent_command(name: &str) -> Result<ShellRuleExpression> {
        let operation = crate::AgentShellCommand::resolve(name)?.canonical_operation_name();
        let rule =
            ShellRuleExpression::for_operation_decision(&operation, None, AgentApprovalRule::Deny)?;
        format!(
            r#"if {{ $request.origin | is ExecutionOrigin::Agent }} {{ {} }}"#,
            rule.as_str()
        )
        .parse()
    }
    use crate::CloudTerrastodonShellExpression as Expression;
    use crate::CommandProfilePolicy;
    use crate::NotebookAgentAccess;
    use crate::SafetyPreflightReport;
    use crate::ShellRuleExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn recursive_review_and_hidden_children() -> Result<()> {
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_execution::DisclosurePolicy;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        // A permitted logging operation must still reject hidden content.
        store.enable_shell_rules(vec![ShellRuleExpression::for_operation_decision(
            &crate::AgentShellCommand::resolve("info")?.canonical_operation_name(),
            None,
            AgentApprovalRule::Allow,
        )?])?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let (mut vars, writer) = live_fixture(&exec)?;
                writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
                vars.set(
                    "secret",
                    CliOutput::facet("secret".to_owned()).with_disclosure(DisclosurePolicy::Hidden),
                )?;
                let target = dir.path().join("untouched");
                let source = format!(
                    "if {{ value true }} {{ open '{}' --mode write | write --text unauthorized-write }}",
                    target.display()
                );
                assert!(
                    !source
                        .parse::<Expression>()?
                        .is_read_only_with_variables(&vars)?
                );
                assert!(source.parse::<Expression>()?.review_read_only().is_err());
                assert!(
                    source
                        .parse::<Expression>()?
                        .prepare_read_only(&exec, None)
                        .await
                        .is_err()
                );
                for expr in [
                    format!("[1] | map {{ {source} }}"),
                    format!("[1] | for-each \"{source} | shape --depth={{}}\""),
                ] {
                    let run = async {
                        expr.parse::<Expression>()?
                            .prepare_read_only(&exec, None)
                            .await?
                            .invoke_with_variables(&exec, &vars)
                            .await
                    };
                    assert!(run.await.is_err(), "{expr}");
                }
                assert!(!target.exists());
                for source in [
                    "[1] | select { var show secret }",
                    "[1] | map { var show secret }",
                    "[1] | select { x = $_ } | extend { y = var show secret }",
                    r#"[1] | where { var show secret | is '"secret"' } | count"#,
                    "[1] | for-each 'echo x | shape --depth={} ; var show secret'",
                    "[1] | for-each --keep-errors 'echo x | shape --depth={} ; var show secret'",
                    "$heard | map { var show secret }",
                    "$secret | chars | count",
                    "$secret | substring --start 0 --length 1 | lines | count",
                    r#"$leak = 0; if { $secret | is '"secret"' } { $leak = 1 }; $leak"#,
                ] {
                    let output = source
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables(&exec, Some(&vars), false)
                        .await?
                        .invoke_with_variables_mut(&exec, &mut vars)
                        .await?;
                    assert!(output.provenance().has_hidden_content(), "{source}");
                    if source.ends_with("count") || source.ends_with("$leak") {
                        assert!(output.provenance().predicate_tainted, "{source}");
                    }
                }
                let hidden_stream_count = "$heard | hide | where { $_ == 1 } | count"
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await?;
                assert!(hidden_stream_count.provenance().has_hidden_content());
                assert!(hidden_stream_count.provenance().predicate_tainted);
                let hidden_for_each = r#"value '[1]' | hide | for-each 'echo x | shape --depth={}'"#
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await?;
                assert!(hidden_for_each.provenance().has_hidden_content());
                let hidden_for_each_err =
                    r#"value '["secret-payload"]' | hide | for-each 'echo x | shape --depth={}'"#
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables(&exec, Some(&vars), false)
                        .await?
                        .invoke_with_variables_mut(&exec, &mut vars)
                        .await
                        .expect_err("invalid depth from hidden row must fail");
                assert!(!format!("{hidden_for_each_err:#}").contains("secret-payload"));
                assert!(
                    "echo secret | hide | info"
                        .parse::<Expression>()?
                        .prepare(&exec)
                        .await?
                        .invoke(&exec)
                        .await
                        .is_err()
                );
                eyre::Ok(())
            })
            .await
    }
    fn notebook_executor(
        scope: teamy_cancellation::CancellationScope,
        store: &AgentApprovalStore,
    ) -> Result<CloudTerrastodonExecutor> {
        Ok(CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope.clone(),
        )
        .with_scope_context(
            OperationAuthorizationScopeContext::default()
                .with_notebook_id("book")
                .with_cell_id("cell")
                .with_new_cell_run("audited".into())
                .with_surface(ExpressionSurface::NotebookCell),
        )
        .with_authorization_policy(Arc::new(
            CommandProfilePolicy::for_agent(
                &CommandProfileId::default(),
                // Exercise stream ownership and private-workspace restrictions
                // after admission of the fixture's reads and local assignments.
                &store.enable_shell_rules(vec![
                    "if { $request.read_only | is true } { permit }".parse()?,
                    ShellRuleExpression::for_operation_decision(
                        &crate::AgentShellCommand::resolve("variable set")?
                            .canonical_operation_name(),
                        None,
                        AgentApprovalRule::Allow,
                    )?,
                ])?,
                OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?
                    .for_job(&scope),
            )?
            .with_history(store.history()),
        )))
    }

    #[tokio::test]
    async fn run_as_azure_denial_shows_the_matching_rule_before_dispatch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let error = "run-as agent { az rg list }"
                    .parse::<Expression>()?
                    .prepare_notebook(&exec)
                    .await
                    .err()
                    .expect("missing tenant must fail during preparation");
                let diagnostic = format!("{error:#}");
                let (summary, definition) = diagnostic
                    .split_once("\nRule definition:\n")
                    .unwrap_or_else(|| panic!("missing rule definition in {diagnostic}"));
                assert!(summary.contains("built-in:azure-explicit-identity"));
                assert!(summary.contains("require an explicit --tenant"));
                assert!(
                    definition
                        .contains("$request.canonical_arguments.value.tenant | is unset } {\n")
                );
                assert!(
                    definition.contains("$request.canonical_arguments.value.account | is unset")
                );
                assert!(!definition.contains("auth-source pat"));
                let rows = crate::SafetyHistoryArgs::default().list(&store)?;
                let check = rows
                    .iter()
                    .find(|row| row.command == "azure resource-group list")
                    .unwrap();
                assert_eq!(check.profile, crate::CommandProfileId::base());
                assert_eq!(check.decision, crate::RuleVerdict::Deny);
                assert_eq!(
                    check.contributions.last().unwrap().id.as_str(),
                    "built-in:azure-explicit-identity"
                );
                assert_eq!(
                    check
                        .operation
                        .parse::<cloud_terrastodon_registry::RegisteredShape>()?
                        .shape(),
                    crate::AgentShellCommand::resolve("az rg list")?
                        .registration
                        .shape
                );
                assert!(check.argument_shapes.iter().any(|name| {
                    name.ends_with("::AzureAuthenticationArgs")
                        && name
                            .parse::<cloud_terrastodon_registry::RegisteredShape>()
                            .is_ok()
                }));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_nested_switch_checks_read_only_bodies() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new().with_async_scope(async |scope| {
            let executor = notebook_executor(scope, &store)?;
            let vars = ShellVariables::default();
            for source in [
                "if { value true } { run-as agent { echo hi } }",
                "echo first; if { value false } {} { if { run-as agent { echo yes } } { echo hi } }",
                "value [1] | map { run-as agent { echo hi } }",
                "value [1] | map { x = $_ | map { run-as agent { echo hi } } }",
                "value [1] | for-each 'run-as agent { echo sample } | shape --depth={}'",
            ] {
                let mut expression = source.parse::<Expression>()?;
                assert_eq!(expression.notebook_agent_access()?, NotebookAgentAccess::Run, "{source}");
                assert!(expression.is_read_only_with_variables(&vars)?, "{source}");
                expression.prepare_notebook_with_variables(&executor, Some(&vars), true).await?;
            }
            for source in ["run-as agent { $x = 1 }", "if { echo true } { run-as agent { var unset x } }"] {
                assert!(!source.parse::<Expression>()?.is_read_only_with_variables(&vars)?, "{source}");
            }
            let preview = "if { echo yes } { safety preflight 'run-as agent { echo hi }' }".parse::<Expression>()?;
            assert_eq!(preview.notebook_agent_access()?, NotebookAgentAccess::Preview);
            let literal = "echo 'run-as agent { echo hi }'".parse::<Expression>()?;
            assert_eq!(literal.notebook_agent_access()?, NotebookAgentAccess::None);
            let output = "if { value true } { run-as agent { echo hi } }".parse::<Expression>()?
                .prepare_notebook(&executor).await?.invoke_with_variables(&executor, &vars).await?;
            assert_eq!(output.peek_facet().unwrap().as_str(), Some("hi"));
            eyre::Ok(())
        }).await
    }

    #[tokio::test]
    async fn run_as_row_scope_survives_a_nested_filter() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        store.enable_shell_rules(vec![deny_agent_command("count")?])?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = notebook_executor(scope, &store)?;
                let vars = ShellVariables::default();
                let run = async |source: &str| {
                    source
                        .parse::<Expression>()?
                        .prepare_notebook(&executor)
                        .await?
                        .invoke_with_variables(&executor, &vars)
                        .await
                };
                run("[1] | select { [1] | where { $_ > 0 } | count }").await?;
                run("[1] | select { [1] | run-as agent { where { $_ > 0 } } }; [1] | count")
                    .await?;
                let error = run("[1] | select { [1] | run-as agent { where { $_ > 0 } | count } }")
                    .await
                    .expect_err("agent count must still hit the saved rule");
                assert!(format!("{error:#}").contains("denied by rule"), "{error:#}");
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_preflight_walks_nested_row_programs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        store.enable_shell_rules(vec![deny_agent_command("count")?])?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = notebook_executor(scope, &store)?;
                for source in [
                    "[1] | select { [1] | run-as agent { where { $_ > 0 } | count } }",
                    "[1] | map { n = [1] | run-as agent { count } }",
                    "[1] | select { item = $_ } | extend { n = [1] | run-as agent { count } }",
                ] {
                    let report =
                        preflight(source, &executor, &ShellVariables::default(), &store).await?;
                    assert!(
                        report
                            .stages
                            .iter()
                            .any(|s| s.command == "count" && s.decision == "Deny"),
                        "{source}: {report:?}"
                    );
                }
                let report = preflight(
                    "[1] | for-each 'run-as agent { echo x } | shape --depth={}'",
                    &executor,
                    &ShellVariables::default(),
                    &store,
                )
                .await?;
                assert!(
                    report.stages.iter().any(|s| s.decision == "Deferred"),
                    "{report:?}"
                );
                assert!(
                    store.history().recent(None)?.is_empty(),
                    "A preview is not a live permission check"
                );
                eyre::Ok(())
            })
            .await
    }

    async fn preflight(
        source: &str,
        executor: &CloudTerrastodonExecutor,
        vars: &ShellVariables,
        store: &AgentApprovalStore,
    ) -> Result<crate::SafetyPreflightReport> {
        let output = crate::SafetyPreflightArgs {
            expression: source.into(),
        }
        .invoke(executor, Some(vars), store)
        .await?;
        Ok(output
            .peek_facet()
            .unwrap()
            .get::<crate::SafetyPreflightReport>()?
            .clone())
    }

    fn live_fixture(
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(
        ShellVariables,
        cloud_terrastodon_execution::StreamWriter<facet_value::Value>,
    )> {
        let (writer, history) =
            cloud_terrastodon_execution::StreamHistory::open(CancellationToken::new());
        writer.append(vec![facet_value::Value::from(1u32)])?;
        let stream =
            crate::shell_stream::ShellStream::fixture(executor.caller().clone(), history, None);
        let mut vars = ShellVariables::default();
        vars.streams.lock().unwrap().push(Arc::downgrade(&stream));
        let output = crate::shell_stream_handle::ShellStreamHandle(stream).into_output();
        output
            .live_handle()
            .unwrap()
            .register(executor.live_handles());
        vars.set("heard", output)?;
        Ok((vars, writer))
    }

    #[tokio::test]
    async fn run_as_cancellation_before_the_first_read_opens_no_cursor() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope.clone(), &store)?;
                let (vars, writer) = live_fixture(&exec)?;
                writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
                let stream = crate::shell_stream::handle(vars.get("heard").unwrap())
                    .unwrap()
                    .clone();
                let prepared = "$heard | limit 1 | count"
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?;
                scope.request_cancel("cancel before access");
                assert!(prepared.invoke_with_variables(&exec, &vars).await.is_err());
                assert!(stream.cursors.lock().unwrap().is_empty());
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_admits_subscription_before_first_background_row() -> Result<()> {
        use cloud_terrastodon_execution::OperationAuthorizationDecision;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
        use cloud_terrastodon_execution::ReviewResponseDraft;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let (vars, _writer) = live_fixture(&exec)?;
                let source = "$heard | run-as agent { background }";
                let mut stage = source
                    .parse::<Expression>()?
                    .review_stages(Some(&vars))?
                    .remove(2);
                let agent = stage.scoped_executor(&exec, &store)?.into_owned();
                stage.bind_metadata(
                    &agent,
                    vars.get("heard").unwrap(),
                    crate::stream_consumption::StreamConsumption::Drain,
                )?;
                let request = stage.decision_for_executor(&agent);
                let ReviewResponseDraft::Permit(grant) = ReviewResponseDraft::allow_once(&request)?
                else {
                    panic!()
                };
                let log =
                    OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
                let permit = grant.into_permit_details(&request, jiff::Timestamp::now())?;
                let id = permit.permit_id;
                log.record_decision_for_request(
                    &request,
                    OperationAuthorizationDecisionResponse::permit(permit),
                )?;
                let prepared = source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?;
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let run = crate::with_stream_handler(
                    move |value| {
                        let _ = tx.send(value.handle());
                    },
                    prepared.invoke_with_variables(&exec, &vars),
                );
                let check = async {
                    let handle = rx.recv().await.unwrap();
                    while crate::shell_stream::stream_len(&handle) == Some(0) {
                        tokio::task::yield_now().await;
                    }
                    assert!(
                        !matches!(
                            log.inspect_at(&request, jiff::Timestamp::now())?,
                            OperationAuthorizationDecision::Permit(_)
                        ),
                        "published before charging the grant"
                    );
                    log.revoke_with_cancellation(id, jiff::Timestamp::now(), None, true)?;
                    assert!(exec.cancellation().bail_if_cancelled().is_err());
                    eyre::Ok(handle)
                };
                let (_, checked) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    tokio::join!(run, check)
                })
                .await?;
                checked?;
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_stream_queries_require_the_producer_lease() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let (vars, writer) = live_fixture(&exec)?;
                writer.finish(cloud_terrastodon_execution::StreamEnd::Failed(
                    "private detail".into(),
                ));
                let stream = crate::shell_stream::handle(vars.get("heard").unwrap()).unwrap();
                let id = vars
                    .get("heard")
                    .unwrap()
                    .live_handle()
                    .unwrap()
                    .descriptor()
                    .id;
                let events = format!("job watch {} | count", stream.job)
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables(&exec, &vars)
                    .await?;
                assert_eq!(*events.peek_facet().unwrap().get::<usize>()?, 2);
                for command in [
                    format!("job watch {}", stream.job),
                    format!("job show {}", stream.job),
                    format!("stream show {id}"),
                    "job list".into(),
                    "stream list".into(),
                ] {
                    let run = async |source: &str| {
                        source
                            .parse::<Expression>()?
                            .prepare_notebook_with_variables(&exec, Some(&vars), false)
                            .await?
                            .invoke_with_variables(&exec, &vars)
                            .await
                    };
                    run(&command).await?;
                    let agent = format!("run-as agent {{ {command} }}");
                    let err = run(&agent)
                        .await
                        .expect_err("agent cannot inspect another caller's stream");
                    assert!(
                        format!("{err:#}").contains("LiveStreamHandle"),
                        "{agent}: {err:#}"
                    );
                    let preview = preflight(&agent, &exec, &vars, &store).await?;
                    assert_eq!(preview.stages.last().unwrap().decision, "Ask", "{agent}");
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_first_read_is_the_authorized_consumer() -> Result<()> {
        use cloud_terrastodon_execution::ResourceCapabilityRight::Read;
        use cloud_terrastodon_execution::ResourceCapabilityRight::Subscribe;
        use cloud_terrastodon_execution::StreamEnd;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
                use cloud_terrastodon_execution::ReviewResponseDraft;
                let log =
                    OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
                for prefix in ["", "limit 1 | "] {
                    for middle in ["", "echo | ", "var set copy | ", "hide | "] {
                        let (mut vars, writer) = live_fixture(&exec)?;
                        writer.finish(StreamEnd::Completed);
                        let handle = vars.get("heard").unwrap();
                        let stream = crate::shell_stream::handle(handle).unwrap().clone();
                        let mut expected = handle.live_handle().unwrap().descriptor();
                        expected.required_rights = vec![Read, Subscribe];
                        let source = format!("$heard | {prefix}{middle}run-as agent {{ count }}");
                        let report = preflight(&source, &exec, &vars, &store).await?;
                        let gate = report.stages.last().unwrap();
                        assert!(stream.cursors.lock().unwrap().is_empty());
                        let prepared = source
                            .parse::<Expression>()?
                            .prepare_notebook_with_variables(&exec, Some(&vars), false)
                            .await?;
                        let rejected = prepared
                            .invoke_with_variables_mut(&exec, &mut vars)
                            .await
                            .err();
                        assert_eq!(gate.decision, "Ask", "{source}");
                        assert_eq!(gate.resources, [expected]);
                        assert_eq!(gate.has_hidden_inputs, middle.starts_with("hide"));
                        assert!(
                            rejected
                                .as_ref()
                                .is_some_and(|e| format!("{e:#}").contains("LiveStreamHandle")),
                            "{source}: {rejected:?}"
                        );
                        assert!(stream.cursors.lock().unwrap().is_empty());

                        let (mut vars, writer) = live_fixture(&exec)?;
                        writer.finish(StreamEnd::Completed);
                        let mut handle = vars.get("heard").unwrap().clone_value();
                        let stream = crate::shell_stream::handle(&handle).unwrap().clone();
                        if gate.has_hidden_inputs {
                            handle = handle.with_disclosure(
                                cloud_terrastodon_execution::DisclosurePolicy::Hidden,
                            );
                        }
                        let mut stage = source
                            .parse::<Expression>()?
                            .review_stages(Some(&vars))?
                            .pop()
                            .unwrap();
                        let agent = stage.scoped_executor(&exec, &store)?.into_owned();
                        stage.bind_metadata(
                            &agent,
                            &handle,
                            crate::stream_consumption::StreamConsumption::Drain,
                        )?;
                        let request = stage.decision_for_executor(&agent);
                        let ReviewResponseDraft::Permit(grant) =
                            ReviewResponseDraft::allow_once(&request)?
                        else {
                            panic!()
                        };
                        log.record_decision_for_request(
                            &request,
                            OperationAuthorizationDecisionResponse::permit(
                                grant.into_permit_details(&request, jiff::Timestamp::now())?,
                            ),
                        )?;
                        let report = preflight(&source, &exec, &vars, &store).await?;
                        assert_eq!(report.stages.last().unwrap().decision, "Permit", "{source}");
                        assert!(stream.cursors.lock().unwrap().is_empty());
                        let prepared = source
                            .parse::<Expression>()?
                            .prepare_notebook_with_variables(&exec, Some(&vars), false)
                            .await?;
                        let output = prepared.invoke_with_variables_mut(&exec, &mut vars).await?;
                        assert_eq!(*output.peek_facet().unwrap().get::<usize>()?, 1);
                        assert_eq!(*stream.cursors.lock().unwrap(), [agent.caller().clone()]);
                        assert!(agent.preview_authorization(&request, false).await?.is_err());
                        if middle.starts_with("var") {
                            let saved = vars.get("copy").unwrap();
                            assert_eq!(saved.live_handle().is_some(), prefix.is_empty());
                            assert_eq!(saved.historical_receipt().is_some(), !prefix.is_empty());
                        }
                    }
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_forwarding_preserves_restrictions_but_explicit_values_replace_input()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                for (step, hidden, reads) in [
                    ("limit 1 | hide", true, 1),
                    ("hide | limit 1 | var set copy", true, 1),
                    ("echo literal", false, 0),
                    ("var set copy 42", false, 0),
                ] {
                    let (mut vars, writer) = live_fixture(&exec)?;
                    writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
                    let stream = crate::shell_stream::handle(vars.get("heard").unwrap())
                        .unwrap()
                        .clone();
                    let plan = format!("$heard | {step}")
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables(&exec, Some(&vars), false)
                        .await?;
                    let result = plan.invoke_with_variables_mut(&exec, &mut vars).await?;
                    assert_eq!(result.provenance().has_hidden_content(), hidden, "{step}");
                    assert!(result.live_handle().is_none());
                    assert_eq!(stream.cursors.lock().unwrap().len(), reads);
                    if let Some(saved) = vars.get("copy") {
                        assert_eq!(saved.provenance().has_hidden_content(), hidden);
                    }
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_protected_dependencies_and_hidden_conditions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let (mut vars, writer) = live_fixture(&exec)?;
                writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
                let stream = crate::shell_stream::handle(vars.get("heard").unwrap())
                    .unwrap()
                    .clone();
                let source = "var set changed 1; $heard | run-as agent { run-as agent { count } }";
                let preview = preflight(source, &exec, &vars, &store).await?;
                assert_eq!(preview.stages.last().unwrap().decision, "Ask");
                assert!(vars.get("changed").is_none());
                assert!(stream.cursors.lock().unwrap().is_empty());
                for tail in ["hide", "echo"] {
                    let source = format!("$heard | limit 1 | run-as agent {{ {tail} }}");
                    let preview = preflight(&source, &exec, &vars, &store).await?;
                    assert_eq!(preview.stages.last().unwrap().decision, "Ask");
                    let refused = source
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables(&exec, Some(&vars), false)
                        .await?
                        .invoke_with_variables_mut(&exec, &mut vars)
                        .await;
                    assert!(refused.is_err(), "{source}");
                    assert!(vars.get("saved").is_none());
                    assert!(stream.cursors.lock().unwrap().is_empty());
                }
                // A simulated agent has no private workspace to write. That check
                // precedes the read even when the write would end the pipeline.
                let source = "$heard | limit 1 | run-as agent { var set saved }";
                let denied = source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await
                    .err()
                    .expect("private workspace required");
                assert!(format!("{denied:#}").contains("private chat or human workspace"));
                assert!(stream.cursors.lock().unwrap().is_empty());
                let source = "if { value false } { $heard | run-as agent { count } } { echo ok }";
                source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await?;
                assert!(stream.cursors.lock().unwrap().is_empty());
                let source = "if { value true | hide } { echo yes } { echo no } | echo";
                let preview = preflight(source, &exec, &vars, &store).await?;
                assert!(
                    preview.stages.last().unwrap().has_hidden_inputs,
                    "{preview:?}"
                );
                let result = source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await?;
                assert!(result.provenance().has_hidden_content());
                assert!(result.provenance().predicate_tainted);
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_conditional_preserves_incoming_and_returned_leases() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new().with_async_scope(async |scope| {
            let exec = notebook_executor(scope, &store)?;
            let (vars, writer) = live_fixture(&exec)?;
            writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
            for source in [
                "$heard | if { echo yes } { run-as agent { count } }",
                "$heard | echo | run-as agent { count }",
                "$heard | limit 1 | if { echo yes } { reverse } | run-as agent { count }",
                "$heard | limit 1 | echo | run-as agent { count }",
                "if { echo yes } { $heard } | run-as agent { count }",
                "$heard | limit 1 | if { echo yes } { if { echo yes } { run-as agent { count } } }",
                "if { echo yes } { $heard } { echo no } | run-as agent { count }",
            ] {
                let result = source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables(&exec, &vars)
                    .await;
                assert!(format!("{:#}", result.expect_err(source)).contains("LiveStreamHandle"));
                let preview = preflight(source, &exec, &vars, &store).await?;
                let count = preview.stages.iter().find(|s| s.command == "count").unwrap();
                assert_eq!(count.decision, "Ask", "{source}: {preview:?}");
                assert_eq!(count.resources.len(), 1);
            }
            eyre::Ok(())
        }).await
    }

    #[tokio::test]
    async fn run_as_named_reads_keep_the_materialized_branch_owner() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = notebook_executor(scope, &store)?;
                let (mut vars, writer) = live_fixture(&exec)?;
                writer.finish(cloud_terrastodon_execution::StreamEnd::Completed);
                let rows = "$heard | limit 1 | if { echo yes } { echo }"
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&exec, Some(&vars), false)
                    .await?
                    .invoke_with_variables(&exec, &vars)
                    .await?;
                assert!(rows.live_handle().is_none());
                assert!(rows.historical_receipt().is_some());
                vars.set("saved", rows)?;
                for source in [
                    "run-as agent { var show saved }",
                    "run-as agent { value [1] | set-diff --against saved }",
                ] {
                    let report = preflight(source, &exec, &vars, &store).await?;
                    let gate = report.stages.last().unwrap();
                    assert_eq!(gate.decision, "Ask", "{report:?}");
                    assert_eq!(gate.resources.len(), 1);
                    let run = async {
                        source
                            .parse::<Expression>()?
                            .prepare_notebook_with_variables(&exec, Some(&vars), false)
                            .await?
                            .invoke_with_variables(&exec, &vars)
                            .await
                    };
                    let error = run.await.expect_err(source);
                    assert!(
                        format!("{error:#}").contains("LiveStreamHandle"),
                        "{error:#}"
                    );
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_checks_live_stream_before_reading_rows() -> Result<()> {
        use crate::shell_stream;
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
        use cloud_terrastodon_execution::ReviewResponseDraft;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = notebook_executor(scope, &store)?;
                let mut vars = ShellVariables::default();
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                shell_stream::with_stream_handler(
                    move |value| {
                        let _ = tx.send(value.handle());
                    },
                    shell_stream::run(
                        &executor,
                        executor.caller().clone(),
                        vars.streams.clone(),
                        "fixture".into(),
                        None,
                        |_| Box::pin(async { Ok(CliOutput::facet(vec![1u32, 2])) }),
                    ),
                )
                .await?;
                vars.set("heard", rx.try_recv()?)?;
                let handle = vars.get("heard").unwrap();
                let rendered = handle
                    .render(None, false, executor.cancellation())?
                    .unwrap();
                assert!(rendered.contains(&handle.live_handle().unwrap().receipt_summary()));
                let run = async |source: &str| {
                    source
                        .parse::<Expression>()?
                        .prepare_notebook_with_variables(&executor, Some(&vars), false)
                        .await?
                        .invoke_with_variables(&executor, &vars)
                        .await
                };
                assert_eq!(
                    *run("$heard | snapshot | count")
                        .await?
                        .peek_facet()
                        .unwrap()
                        .get::<usize>()?,
                    2
                );
                assert_eq!(
                    *run("$heard | count")
                        .await?
                        .peek_facet()
                        .unwrap()
                        .get::<usize>()?,
                    2
                );
                for source in [
                    "$heard | run-as agent { count }",
                    "$heard | run-as agent { snapshot }",
                    "run-as agent { var show heard }",
                    "if { echo yes } { $heard | run-as agent { count } }",
                ] {
                    let error = run(source)
                        .await
                        .expect_err("agent must need a stream grant");
                    assert!(
                        format!("{error:#}").contains("LiveStreamHandle"),
                        "{source}: {error:#}"
                    );
                }
                // The profile can stop a write before the live input is bound.
                // Check the operation gate separately from the required stream right.
                let cancel = "$heard | run-as agent { cancel }";
                assert!(run(cancel).await.is_err());
                let report = preflight(cancel, &executor, &vars, &store).await?;
                assert_eq!(report.stages[2].decision, "Ask");
                assert_eq!(
                    report.stages[2].resources[0].required_rights,
                    [cloud_terrastodon_execution::ResourceCapabilityRight::Control]
                );
                let source = "$heard | run-as agent { count }";
                let preview = format!("safety preflight '{source}'")
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&executor, Some(&vars), false)
                    .await?;
                let mut snapshot = vars.clone();
                snapshot.retain_stream_inputs(&preview);
                let report = preview.invoke_with_variables(&executor, &snapshot).await?;
                let count = &report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?
                    .stages[2];
                assert_eq!(count.decision, "Ask");
                assert_eq!(count.resources.len(), 1);
                let branch_plan = "if { value true } { $heard | limit 1 }"
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&executor, Some(&vars), false)
                    .await?;
                let mut retained = vars.clone();
                retained.retain_stream_inputs(&branch_plan);
                assert!(retained.get("heard").is_some());

                let mut stage = source
                    .parse::<Expression>()?
                    .review_stages(Some(&vars))?
                    .remove(2);
                let agent = stage.scoped_executor(&executor, &store)?.into_owned();
                stage.bind_metadata(
                    &agent,
                    vars.get("heard").unwrap(),
                    crate::stream_consumption::StreamConsumption::Drain,
                )?;
                let request = stage.decision_for_executor(&agent);
                let ReviewResponseDraft::Permit(grant) = ReviewResponseDraft::allow_once(&request)?
                else {
                    panic!("expected a one-call permit");
                };
                OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?
                    .record_decision_for_request(
                        &request,
                        OperationAuthorizationDecisionResponse::permit(
                            grant.into_permit_details(&request, jiff::Timestamp::now())?,
                        ),
                    )?;
                // Neither kind of inspection can spend a grant reserved for dispatch.
                assert!(agent.preview_authorization(&request, false).await?.is_ok());
                agent.inspect_authorization_request(&request).await?;
                assert_eq!(*run(source).await?.peek_facet().unwrap().get::<usize>()?, 2);
                assert!(
                    run(source).await.is_err(),
                    "the stream grant must be spent once"
                );
                let handle = vars.get("heard").unwrap().live_handle().unwrap();
                assert!(executor.revoke_owned_handle(handle.handle_id()));
                assert!(
                    run("$heard | count").await.is_err(),
                    "revocation must also stop the owner"
                );
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_background_stream_belongs_to_the_producer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = notebook_executor(scope, &store)?;
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let plan = "run-as agent { echo hi | background }"
                    .parse::<Expression>()?
                    .prepare_notebook(&executor)
                    .await?;
                crate::with_stream_handler(
                    move |value| {
                        let _ = tx.send(value.handle());
                    },
                    plan.invoke_with_variables(&executor, &ShellVariables::default()),
                )
                .await?;
                let handle = rx.try_recv()?;
                let owner = handle.live_handle().unwrap().descriptor().owner;
                assert_eq!(owner.origin(), ExecutionOrigin::Agent);
                assert_eq!(owner.notebook_id(), Some("book"));
                assert!(executor.caller().is_human());
                let mut vars = ShellVariables::default();
                vars.set("agent_stream", handle)?;
                let block_plan = "run-as agent { $agent_stream | limit 1 }"
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables(&executor, Some(&vars), false)
                    .await?;
                let mut retained = vars.clone();
                retained.retain_stream_inputs(&block_plan);
                assert!(retained.get("agent_stream").is_some());
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_nested_chat_check_preserves_the_initiating_cell() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let id = store
            .chats()
            .create(
                "local".parse()?,
                "Own chat".into(),
                String::new(),
                ExecutionOrigin::User,
            )?
            .chat_id;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor =
                    notebook_executor(scope, &store)?.with_caller(CallerPrincipal::NotebookCell {
                        notebook_id: "book".into(),
                        cell_id: "cell".into(),
                        origin: ExecutionOrigin::Agent,
                        chat_id: Some(id.to_string()),
                    });
                let run = async |source: String| {
                    source
                        .parse::<Expression>()?
                        .prepare_notebook(&executor)
                        .await?
                        .invoke_with_rule_store(&executor, &store)
                        .await
                };
                run(format!("agent chat status {id}")).await?;
                run(format!(
                    "if {{ echo yes }} {{ run-as agent {{ agent chat status {id} }} }}"
                ))
                .await?;
                let other = crate::AgentChatThreadId::new();
                let error = run(format!("if {{ echo yes }} {{ agent chat status {other} }}"))
                    .await
                    .expect_err("foreign chat must be denied");
                assert!(
                    format!("{error:#}").contains("only their own chat"),
                    "{error:#}"
                );
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn run_as_plans_the_azure_caller_without_binding_a_pipeline_value() -> Result<()> {
        let stages =
            "run-as agent { az rg list --tenant badone --account supersecret }; echo human"
                .parse::<Expression>()?
                .review_notebook_with_variables(&ShellVariables::default())?
                .expect("executable stages");
        assert!(stages[0].is_caller_transition());
        assert_eq!(stages[1].run_as, Some(ShellRunAs::Agent));
        assert!(!stages[1].needs_pipeline_input);
        assert_eq!(stages[2].run_as, None);
        Ok(())
    }

    #[tokio::test]
    async fn run_as_preserves_input_and_restores_the_statement_caller() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let context = OperationAuthorizationScopeContext::default()
            .with_notebook_id("book")
            .with_cell_id("cell")
            .with_surface(ExpressionSurface::NotebookCell);
        let reviewed = "echo blocked"
            .parse::<Expression>()?
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, context.clone());
        let rule = ShellRuleExpression::for_agent_denial(&reviewed, &["text".into()], false)?;
        store.enable_test_reads()?;
        let policy = store.enable_shell_rules(vec![
            rule,
            r#"if { $request.origin | is '"user"' } { permit }"#.parse()?,
        ])?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let exec = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_scope_context(context)
                .with_authorization_policy(Arc::new(
                    CommandProfilePolicy::for_agent(
                        &CommandProfileId::default(),
                        &policy,
                        OperationAuthorizationDecisionLog::in_memory(),
                    )?,
                ));
                let mut vars = ShellVariables::default();
                for (source, expected) in [
                    ("run-as agent { echo hi }; echo blocked", "blocked"),
                    ("$out = run-as agent { echo hi }", "hi"),
                    ("$out | run-as agent { echo } | var set copy", "hi"),
                    ("run-as agent { echo one; echo two }; echo blocked", "blocked"),
                    ("echo hello | run-as agent { echo }", "hello"),
                    ("run-as agent { echo hi }", "hi"),
                    ("run-as agent { run-as agent { echo hi } }", "hi"),
                ] {
                    let plan = source
                        .parse::<Expression>()?
                        .prepare_notebook(&exec)
                        .await?;
                    let output = plan.invoke_with_variables_mut(&exec, &mut vars).await?;
                    assert_eq!(output.peek_facet().unwrap().as_str(), Some(expected));
                }
                let denied = "echo before; run-as agent { echo before; echo blocked }"
                    .parse::<Expression>()?
                    .prepare_notebook(&exec)
                    .await;
                let error = denied.err().expect("must fail before dispatch");
                assert!(format!("{error:#}").contains("Denied"), "{error:#}");
                let preview = "safety preflight 'run-as agent { echo blocked }; echo blocked'"
                    .parse::<Expression>()?
                    .prepare_notebook(&exec)
                    .await?
                    .invoke_with_variables(&exec, &vars)
                    .await?;
                let report = preview.peek_facet().unwrap().get::<SafetyPreflightReport>()?;
                assert_eq!(report.stages[1].decision, "Deny");
                assert_eq!(report.stages[2].decision, "Permit");
                let preview = "safety preflight 'if { echo yes } { if { echo yes } { run-as agent { echo blocked } } } { echo blocked }'"
                    .parse::<Expression>()?.prepare_notebook(&exec).await?
                    .invoke_with_variables(&exec, &vars).await?;
                let report = preview.peek_facet().unwrap().get::<SafetyPreflightReport>()?;
                assert_eq!(report.stages[5].decision, "Deny");
                assert!(report.stages[5].reason.starts_with("if then / if then / "));
                assert_eq!(report.stages[6].decision, "Permit");
                let preview = "safety preflight 'echo data | hide | run-as agent { echo }; echo clean'"
                    .parse::<Expression>()?
                    .prepare_notebook(&exec)
                    .await?
                    .invoke_with_variables(&exec, &vars)
                    .await?;
                let report = preview.peek_facet().unwrap().get::<SafetyPreflightReport>()?;
                assert!(report.stages[3].has_hidden_inputs);
                assert!(!report.stages[4].has_hidden_inputs);
                assert!(
                    "run-as agent { count }"
                        .parse::<Expression>()?
                        .prepare_notebook(&exec)
                        .await
                        .is_err()
                );
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn run_as_rejects_human_before_any_statement_can_execute() {
        let err = "run-as agent | echo hi"
            .parse::<Expression>()
            .err()
            .unwrap();
        assert!(format!("{err:#}").contains("run-as agent { ... }"));
        let caller = ShellRunAs::Agent.caller(&CallerPrincipal::NotebookCell {
            notebook_id: "book".into(),
            cell_id: "cell".into(),
            origin: ExecutionOrigin::User,
            chat_id: Some("original".into()),
        });
        assert_eq!(caller.chat_id(), Some("original"));
        for source in [
            "run-as human | echo hi",
            "run-as agent { run-as human | echo hi }",
            "echo first; run-as human | echo hi",
        ] {
            assert!(source.parse::<Expression>().is_err(), "{source}");
        }
    }

    #[tokio::test]
    async fn run_as_checks_the_embedded_store_and_requires_an_agent_notebook_policy() -> Result<()>
    {
        use crate::CloudTerrastodonShellContext;
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let rules = store.enable_shell_rules(vec![
            deny_agent_command("echo")?,
            r#"if { $request.origin | is '"user"' } { permit }"#.parse()?,
        ])?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let source = "run-as agent { echo hi }";
                let denied = source
                    .parse::<Expression>()?
                    .prepare_in(
                        &executor,
                        None,
                        None,
                        None,
                        CloudTerrastodonShellContext::terminal(),
                        &store,
                    )
                    .await
                    .err()
                    .expect("the embedded store denies echo");
                assert!(
                    format!("{denied:#}").contains("denied by rule"),
                    "{denied:#}"
                );

                let human = executor
                    .with_scope_context(
                        OperationAuthorizationScopeContext::default()
                            .with_notebook_id("book")
                            .with_cell_id("cell")
                            .with_surface(ExpressionSurface::NotebookCell),
                    )
                    .with_authorization_policy(Arc::new(CommandProfilePolicy::new(
                        crate::CommandProfile::default(),
                        rules.shell_rules().to_vec(),
                        OperationAuthorizationDecisionLog::in_memory(),
                    )));
                let denied = source
                    .parse::<Expression>()?
                    .prepare_notebook_with_variables_in(&human, None, false, &store)
                    .await
                    .err()
                    .expect("a human profile is insufficient");
                assert!(
                    format!("{denied:#}").contains("Missing notebook agent policy"),
                    "{denied:#}"
                );
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn run_as_respects_saved_rules_and_preserves_chat_identity() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        store.enable_test_reads()?;
        let policy = store.enable_shell_rules(vec![deny_agent_command("echo")?])?;
        let stages = "run-as agent { echo hi }; echo hi"
            .parse::<Expression>()?
            .review_stages(None)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let parent = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_scope_context(
                    OperationAuthorizationScopeContext::default()
                        .with_notebook_id("book")
                        .with_cell_id("cell")
                        .with_surface(ExpressionSurface::NotebookCell),
                )
                .with_authorization_policy(Arc::new(
                    CommandProfilePolicy::for_agent(
                        &CommandProfileId::default(),
                        &policy,
                        OperationAuthorizationDecisionLog::in_memory(),
                    )?,
                ));
                let agent = stages[1].scoped_executor(&parent, &store)?;
                let request = stages[1].decision_for_executor(&agent);
                assert!(agent.preview_authorization(&request, false).await.is_err());
                let human = stages[2].scoped_executor(&parent, &store)?;
                human
                    .inspect_authorization_request(&stages[2].decision_for_executor(&human))
                    .await?;
                let chat = parent.clone().with_caller(CallerPrincipal::AgentChat {
                    chat_id: "original".into(),
                });
                for stage in &stages {
                    assert_eq!(
                        stage.scoped_executor(&chat, &store)?.caller(),
                        chat.caller()
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}
