//! Behavioral tests ported from the deleted `agent_chat_tool_handler_tests.rs`.
//!
//! These scenarios exercise the shell pipeline contracts that Agent Chat relies
//! on, without a chat store or any live Azure/DevOps request.

use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::CloudTerrastodonShellExpression;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

#[tokio::test]
async fn shared_azure_schema_requires_both_selectors_for_agents() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::Agent);
            for (command, reason) in [
                ("az rg list --account work", "require an explicit --tenant"),
                ("az rg list --tenant work", "require an explicit --account"),
                (
                    "az devops work-item show 123 --org example --project Example --account work",
                    "require an explicit --tenant",
                ),
                (
                    "az devops work-item show 123 --org example --project Example --tenant work",
                    "require an explicit --account",
                ),
                (
                    "az rg browse --account work --tenant work",
                    "not registered for the shell",
                ),
                ("az role assignment create", "not registered for the shell"),
            ] {
                let result = match command.parse::<CloudTerrastodonShellExpression>() {
                    Ok(expression) => expression.prepare(&executor).await,
                    Err(error) => Err(error),
                };
                let Err(error) = result else {
                    panic!("agent pipeline accepted {command}");
                };
                assert!(format!("{error:#}").contains(reason));
            }
            let tenant_default: CloudTerrastodonShellExpression =
                "az tenant show-default".parse()?;
            assert!(
                tenant_default
                    .review_read_only()?
                    .iter()
                    .all(|stage| stage.subspace_snapshot().is_read_only()),
                "az tenant show-default should be registered as a read-only shell operation"
            );
            let devops_only = ShellRuleEngine::new(vec![ShellRuleEntry {
                id: ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID.parse()?,
                expression: ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_EXPRESSION
                    .parse()?,
            }]);
            let executor = executor.with_authorization_policy(Arc::new(devops_only));
            // An explicit disabled source exercises argument admission without
            // reading the machine's default account or acquiring credentials.
            for (command, reason) in [
                ("az rg list --auth-source none", "authentication is disabled"),
                (
                    "az devops work-item show 123 --org example --project Example --auth-source none",
                    "require an explicit --account",
                ),
            ] {
                let expression: CloudTerrastodonShellExpression = command.parse()?;
                let Err(error) = expression.prepare(&executor).await else {
                    panic!("agent pipeline accepted {command}");
                };
                assert!(format!("{error:#}").contains(reason), "{error:#}");
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn notebook_iteration_binds_values_and_rejects_nested_writes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let mut variables = ShellVariables::default();
            let name = variables.store(CliOutput::facet(vec!["1".to_owned(), "2".to_owned()]));
            let expression: CloudTerrastodonShellExpression =
                format!("var show {name} | for-each 'echo sample | shape --depth={{}}'").parse()?;
            let output = expression
                .prepare_read_only(&executor, None)
                .await?
                .invoke_with_variables(&executor, &variables)
                .await?;
            assert_eq!(
                output
                    .peek_facet()
                    .unwrap()
                    .into_list_like()?
                    .iter()
                    .count(),
                2
            );

            let commands = variables.store(CliOutput::facet(vec!["echo".to_owned(), "time".to_owned()]));
            let expression: CloudTerrastodonShellExpression = format!(
                "var show {commands} | for-each --keep-errors 'agent rule add --command={{}} --action deny'"
            ).parse()?;
            let output = expression
                .prepare_read_only(&executor, None)
                .await?
                .invoke_with_variables(&executor, &variables)
                .await?;
            let report = output
                .render(Some(OutputFormat::Json), false, executor.cancellation())?
                .unwrap();
            assert_eq!(
                report
                    .matches("agent rule add is unavailable in read-only mode")
                    .count(),
                2,
                "{report}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn row_pipelines_project_filter_and_extend_explicit_records() -> Result<()> {
    CancellationToken::new().with_async_scope(async |scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        );
        let run = async |expression: &str| {
            let output = expression.parse::<CloudTerrastodonShellExpression>()?
                .prepare_read_only(&executor, None).await?.invoke(&executor).await?;
            eyre::Ok(output.render(None, true, executor.cancellation())?.unwrap())
        };
        #[derive(facet::Facet, Debug, PartialEq)]
        struct Row {
            item: u32,
            plus_one: u32,
            somename: String,
            b: u32,
        }
        let json = run("[1, 2, 3] | ? { $_ >= 2 } | select { item: $_, plus_one = $_ + 1 } | extend somename=$_.plus_one as json, b:4 | as json").await?;
        assert_eq!(facet_json::from_str::<Vec<Row>>(&json)?, [
            Row { item: 2, plus_one: 3, somename: "3".to_owned(), b: 4 },
            Row { item: 3, plus_one: 4, somename: "4".to_owned(), b: 4 },
        ]);
        let json = run(r#"["one | echo two"] | project { echo $_ } | as json"#).await?;
        assert_eq!(facet_json::from_str::<Vec<String>>(&json)?, ["one | echo two"]);
        for request in [
            "[1] | map { agent rule add --command=echo --action=deny }",
            "[1] | extend value = agent rule add --command=echo --action=deny",
            "[1] | where { agent rule add --command=echo --action=deny }",
        ] {
            let expression = request.parse::<CloudTerrastodonShellExpression>()?;
            assert!(format!("{:#}", expression.review_read_only().unwrap_err()).contains("unavailable in a read-only row pipeline"));
        }
        let agent = executor.with_origin(ExecutionOrigin::Agent);
        let expression = "[1] | % { echo $_ }".parse::<CloudTerrastodonShellExpression>()?;
        assert!(format!("{:#}", expression.prepare_read_only(&agent, None).await.err().unwrap()).contains("require a human shell session"));
        Ok(())
    }).await
}

#[tokio::test]
async fn collection_aliases_default_to_one_and_preserve_row_order() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for (expression, expected) in [
                ("[3, 1, 2] | first", &[3][..]),
                ("[3, 1, 2] | top", &[3][..]),
                ("[3, 1, 2] | last", &[2][..]),
                ("[3, 1, 2] | last 2", &[1, 2][..]),
                ("[3, 1, 2] | reverse", &[2, 1, 3][..]),
                ("[3, 1, 2] | rev | take 2", &[2, 1][..]),
                ("[3, 1, 2] | rev | last 2", &[1, 3][..]),
                ("[3, 1, 3, 2, 1] | unique", &[3, 1, 2][..]),
                (
                    r#"[{"id":3},{"id":1},{"id":3}] | distinct | get id"#,
                    &[3, 1][..],
                ),
                (
                    r#"[{"id":3},{"id":1},{"id":2}] | get id | last 2"#,
                    &[1, 2][..],
                ),
            ] {
                let output = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                let json = output
                    .render(Some(OutputFormat::Json), false, executor.cancellation())?
                    .unwrap();
                assert_eq!(
                    facet_json::from_str::<Vec<i32>>(&json)?,
                    expected,
                    "{expression}"
                );
            }
            for (expression, expected) in [
                ("[3, 1, 3] | count", 3),
                ("[3, 1, 3] | distinct | count", 2),
                ("[] | count", 0),
            ] {
                let output = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                let json = output
                    .render(Some(OutputFormat::Json), false, executor.cancellation())?
                    .unwrap();
                assert_eq!(
                    facet_json::from_str::<usize>(&json)?,
                    expected,
                    "{expression}"
                );
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn identity_lists_prepare_without_authentication_and_require_command_approval() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::Agent);
            let mut policy = AgentApprovalPolicy::default();
            for (input, expected) in [
                ("account list", "account list"),
                ("az tenant list", "azure tenant list"),
            ] {
                let expression: CloudTerrastodonShellExpression = input.parse()?;
                let prepared = expression.prepare(&executor).await?;
                let reviews = prepared.stages();
                let [stage] = reviews.as_slice() else {
                    panic!("expected one command for {input}");
                };
                assert_eq!(stage.command, expected);
                assert!(!prepared.needs_work_cache());
                assert_eq!(
                    prepared.approval_evaluations(&policy)?[0]
                        .evaluation
                        .effective_rule,
                    AgentApprovalRule::Ask
                );
                policy.set(
                    &AgentApprovalTarget::Command(stage.command.clone()),
                    AgentApprovalRule::Allow,
                );
                assert_eq!(
                    prepared.approval_evaluations(&policy)?[0]
                        .evaluation
                        .effective_rule,
                    AgentApprovalRule::Allow
                );
            }
            let pipeline = "account list | limit 5".parse::<CloudTerrastodonShellExpression>()?;
            let prepared = pipeline.prepare(&executor).await?;
            let reviews = prepared.stages();
            let [account, limit] = reviews.as_slice() else {
                panic!("expected a two-stage pipeline");
            };
            assert_eq!(account.invocation, "account list");
            assert_eq!(limit.invocation, "limit 5");
            assert_eq!(account.notes.len(), 1);
            assert!(
                "account logout all"
                    .parse::<CloudTerrastodonShellExpression>()
                    .is_err()
            );
            Ok(())
        })
        .await
}
