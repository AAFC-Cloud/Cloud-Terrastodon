use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_entrypoint::Cli;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::Store;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfilePolicy;
use cloud_terrastodon_shell::HelpCommand;
use cloud_terrastodon_shell::OperationAddress;
use cloud_terrastodon_shell::RuleTestResult;
use cloud_terrastodon_shell::RuleVerdict;
use cloud_terrastodon_shell::SafetyPreflightReport;
use cloud_terrastodon_shell::ShellRuleEngine;
use cloud_terrastodon_shell::ShellVariables;
use cloud_terrastodon_shell::mod_store;
use cloud_terrastodon_shell::use_host_catalogue;
use eyre::Result;
use jiff::Timestamp;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

fn assert_isolated() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("CTMP_CHILD_TEST")?);
    assert!(root.starts_with(std::env::temp_dir()) && root != std::env::temp_dir());
    assert_eq!(
        std::path::PathBuf::from(std::env::var("CLOUD_TERRASTODON_PROFILE")?),
        root
    );
    assert_eq!(
        std::path::PathBuf::from(std::env::var("CTMP_HOME")?),
        root.join("mods")
    );
    Ok(())
}

/// Point CTMP_STAGED at a directory with three post-link fixture executables
/// and CTMP_HOST at the CLI built from this checkout. No installed data used.
#[tokio::test]
#[ignore = "requires staged Transcriber, TTS, rain-gauge and CT binaries"]
async fn live_notebook() -> Result<()> {
    use cloud_terrastodon_shell::CloudTerrastodonShellContext;
    use cloud_terrastodon_shell::ShellShapeType;
    use std::path::PathBuf;
    use std::process::Command;
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let marker = root.path().join("launched");
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "live_notebook", "--ignored", "--nocapture"])
            .env("CTMP_CHILD_TEST", root.path())
            .env("CLOUD_TERRASTODON_PROFILE", root.path())
            .env("CTMP_HOME", root.path().join("mods"))
            .env("CTMP_TEST_LAUNCH_MARKER", &marker)
            .status()?;
        assert!(status.success());
        assert!(!marker.exists());
        return Ok(());
    }
    assert_isolated()?;
    use_host_catalogue();
    let staged = PathBuf::from(std::env::var("CTMP_STAGED")?);
    let host = std::env::var("CTMP_HOST")?;
    let store = mod_store()?;
    let companions = std::env::var_os("CTMP_COMPANIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| staged.clone());
    for name in [
        "teamy-transcriber/teamy-transcriber.exe",
        "teamy-tts/teamy-tts.exe",
    ] {
        store.add(&companions.join(name), true, None)?;
    }
    store.add(&staged.join("rain-gauge.exe"), true, None)?;
    let initial = store.snapshot()?;
    let key = |id: &str| {
        initial
            .rows
            .iter()
            .find(|r| r.id == id)
            .unwrap()
            .key
            .clone()
    };
    let mut edits = vec![];
    for id in [
        "shell",
        "azure",
        "teamy-tts",
        "teamy-transcriber",
        "rain-gauge",
    ] {
        edits.extend([Change::Permit(key(id)), Change::Activate(key(id))]);
    }
    store.change(&edits)?;
    let destinations = OperationAddress::destinations(&store.snapshot()?);
    let (id, _, _, address) = &destinations[0];
    assert_eq!(*id, format!("{}/readings", key("rain-gauge")));
    address.resolve()?;
    "ct az resource-group list | table --filter location=canadacentral --sort name --descending"
        .parse::<OperationAddress>()?
        .resolve()?;
    for source in ["tts say hello", "transcriber microphone transcribe words"] {
        let error = source.parse::<OperationAddress>().unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot run in a page"),
            "{error:#}"
        );
    }
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let mut variables = ShellVariables::default();
            for (source, expected) in [
                ("transcriber model show | select exists | shape", "bool"),
                (
                    "tts model show glados | select sample_rate_hz | shape",
                    "u32",
                ),
                (
                    "rain recent | select station | select code | shape",
                    "Vec<String>",
                ),
                ("rain recent | select millimetres | shape", "Vec<u32>"),
            ] {
                let plan = source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?;
                assert!(!plan.stages()[0].will_execute);
                let result = plan
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                assert_eq!(
                    result.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?[0].type_name,
                    expected
                );
            }
            for source in [
                "tts model show glados | select exists",
                "transcriber model show | select sample_rate_hz",
                "rain recent | select local",
                "rain reset | shape",
                "tts model show",
            ] {
                assert!(
                    source
                        .parse::<CloudTerrastodonShellExpression>()
                        .and_then(|expr| expr.review_notebook_with_variables(&variables))
                        .is_err(),
                    "{source}"
                );
            }
            for (action, visible) in [("deactivate", false), ("activate", true)] {
                let result = Command::new(&host)
                    .args(["mod", action, &key("rain-gauge")])
                    .output()?;
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
                assert_eq!(address.resolve().is_ok(), visible);
                assert_eq!(
                    OperationAddress::destinations(&store.snapshot()?).len(),
                    usize::from(visible)
                );
                let help = "help list --short"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                let paths = help.peek_facet().unwrap().get::<Vec<String>>()?;
                assert_eq!(paths.iter().any(|p| p == "rain-gauge recent"), visible);
                assert_eq!(
                    AgentShellCommand::discover(
                        &CloudTerrastodonShellContext::agent_chat(true, false),
                        true
                    )?
                    .iter()
                    .any(|(p, _)| p == "rain-gauge recent"),
                    visible
                );
            }
            Ok(())
        })
        .await
}

// The application catalogue and its profile are process-global. Link the complete host
// and activate it only in a fresh child with a temporary profile.
fn isolated_host(test: &str) -> Result<Option<&'static Store>> {
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", test, "--nocapture"])
            .env("CTMP_CHILD_TEST", root.path())
            .env("CLOUD_TERRASTODON_PROFILE", root.path())
            .env("CTMP_HOME", root.path().join("mods"))
            .status()?;
        assert!(status.success());
        return Ok(None);
    }
    let _ = std::any::TypeId::of::<Cli>();
    assert_isolated()?;
    use_host_catalogue();
    Ok(Some(mod_store()?))
}

#[tokio::test]
async fn update_all_builtin_commands() -> Result<()> {
    let Some(store) = isolated_host("update_all_builtin_commands")? else {
        return Ok(());
    };
    let initial = store.snapshot()?;
    let mut previous = initial.catalogue.resolve(&initial.rows[0].key)?.0.clone();
    previous.digest = "0".repeat(64);
    // Start with a selected older build. Only the new host's commands should
    // participate in ownership checks after the update.
    for descriptor in &mut previous.manifest.mods {
        descriptor.commands.clear();
    }
    let old = Store::new(Store::profile(), previous)?;
    let enable = old
        .snapshot()?
        .rows
        .into_iter()
        .filter(|row| row.present)
        .flat_map(|row| [Change::Permit(row.key.clone()), Change::Activate(row.key)])
        .collect::<Vec<_>>();
    old.change(&enable)?;
    let updates = store
        .snapshot()?
        .builtin_updates()
        .flat_map(|(previous, current)| {
            [
                Change::Deactivate(previous.to_owned()),
                Change::Permit(current.key.clone()),
                Change::Activate(current.key.clone()),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(updates.len(), initial.rows.len() * 3);
    let updated = store.change(&updates)?;
    assert!(updated.has_builtin("shell"));
    assert!(updated.has_builtin("cloud-terrastodon"));
    for row in initial.rows {
        updated.require_active(&row.key)?;
    }

    for path in ["test list", "test run"] {
        assert_eq!(
            AgentShellCommand::resolve(path)?.mod_id(),
            "cloud-terrastodon"
        );
    }
    assert!(AgentShellCommand::resolve("test").is_err());
    assert_eq!(AgentShellCommand::resolve("safety test")?.mod_id(), "shell");
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );
            let help = HelpCommand {
                command: vec!["safety".into(), "test".into()],
                short: false,
                text: true,
            }
            .preview(&scope)?;
            assert!(
                help.contains("--profile") && help.contains("--disclose"),
                "{help}"
            );

            // Resolve the host's runtime test command inside a dry run. Neither
            // that command nor its registered verification cases should execute.
            let output = "test list | safety test --profile default"
                .parse::<CloudTerrastodonShellExpression>()?
                .invoke(&executor)
                .await?;
            let verdicts = output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
            assert_eq!(verdicts.len(), 1);
            assert_eq!(verdicts[0].command, "test list");
            assert_eq!(verdicts[0].effective_execute, RuleVerdict::Ask);
            assert_eq!(verdicts[0].effective_disclose, RuleVerdict::Ask);
            let cli: Cli =
                figue::from_slice(&["safety", "test", "--profile", "default", "test list"])
                    .into_result()?
                    .get();
            let quoted = cli.invoke(&scope, &executor, None).await?;
            assert_eq!(
                quoted.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?,
                verdicts
            );

            let preview = "safety preflight 'safety rule list'"
                .parse::<CloudTerrastodonShellExpression>()?
                .invoke(&executor)
                .await?;
            let stages = &preview
                .peek_facet()
                .unwrap()
                .get::<SafetyPreflightReport>()?
                .stages;
            assert_eq!(stages.len(), 1);
            assert_eq!(stages[0].command, "safety rule list");
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn exact_management_grants() -> Result<()> {
    let Some(store) = isolated_host("exact_management_grants")? else {
        return Ok(());
    };
    let initial = store.snapshot()?;
    let key = |id: &str| {
        initial
            .rows
            .iter()
            .find(|r| r.id == id)
            .unwrap()
            .key
            .clone()
    };
    assert!(initial.rows.iter().all(|row| !row.permitted));
    let Err(error) = "help list".parse::<CloudTerrastodonShellExpression>() else {
        panic!("shell must be disabled")
    };
    assert!(format!("{error:#}").contains("shell mod is disabled"));
    for id in ["shell", "cloud-terrastodon", "ollama"] {
        store.change(&[Change::Permit(key(id)), Change::Activate(key(id))])?;
    }
    for source in [
        "ollama run demo --prompt hello",
        "echo hello | ollama run demo",
    ] {
        source
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?;
        let error = source.parse::<OperationAddress>().unwrap_err();
        assert!(
            format!("{error:#}").contains("ollama run cannot run in a page"),
            "{error:#}"
        );
    }
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let base = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let variables = ShellVariables::default();
            // Preparing this real write must leave its one use for execution.
            let start = "ollama server start";
            let approved = base.with_origin(ExecutionOrigin::User);
            let stage = start
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook_with_variables(&variables)?
                .unwrap()
                .remove(0);
            let log = OperationAuthorizationDecisionLog::in_memory();
            let id = OperationAuthorizationPermitDetails::new_permit_id();
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                OperationAuthorizationPermitDetails {
                    pipeline_match: None,
                    resource_grants: Vec::new(),
                    granted_by: None,
                    review_tx_id: None,
                    delegatable: false,
                    permit_id: id,
                    operation: stage.operation_name.clone(),
                    granted_at: Timestamp::now(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: Some(1),
                    scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
                    argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                    approved_subspace_snapshot: stage.subspace_snapshot(),
                    rule_id: None,
                    note: None,
                },
            ))?;
            let approved = approved.with_authorization_policy(Arc::new(CommandProfilePolicy::new(
                CommandProfile::default(),
                vec![],
                log.clone(),
            )));
            for _ in 0..2 {
                start
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&approved, Some(&variables), false)
                    .await?;
                assert_eq!(log.usage_count(id)?, 0);
            }
            let request = stage.to_decision_request(ExecutionOrigin::User, Default::default());
            // Dispatch the real CLI root. Deny its nested request before it
            // touches any local server or starts a daemon on the test machine.
            let child = stage.subspace_snapshot().children.remove(0);
            assert!(child.operation.ends_with("OllamaServerStartRequest"));
            log.record_decision(OperationAuthorizationDecisionResponse::Deny(
                OperationAuthorizationDenyDetails {
                    decided_at: Timestamp::now(),
                    operation: child.operation,
                    reason: "stop before server startup".into(),
                    scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
                    rule_id: None,
                    rule_definition: None,
                },
            ))?;
            let error = start
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&approved, Some(&variables), false)
                .await?
                .invoke_with_variables(&approved, &variables)
                .await
                .err()
                .unwrap();
            assert!(
                format!("{error:#}").contains("stop before server startup"),
                "{error:#}"
            );
            assert_eq!(log.usage_count(id)?, 1);
            assert!(
                approved
                    .evaluate_authorization_request(&request)
                    .await
                    .is_err()
            );
            for (origin, id) in [
                (ExecutionOrigin::User, "azure"),
                (ExecutionOrigin::Agent, "source"),
            ] {
                let target = key(id);
                let expression = |key: &str| {
                    format!("mod permit --activate {key}")
                        .parse::<CloudTerrastodonShellExpression>()
                };
                let log = OperationAuthorizationDecisionLog::in_memory();
                let mut executor = base.with_origin(origin);
                executor = match origin {
                    ExecutionOrigin::User => executor.with_authorization_policy(Arc::new(
                        CommandProfilePolicy::new(CommandProfile::default(), vec![], log.clone()),
                    )),
                    ExecutionOrigin::Agent => executor.with_authorization_policy(Arc::new(
                        ShellRuleEngine::new(vec![]).with_decision_log(log.clone()),
                    )),
                };
                let stages = expression(&target)?
                    .review_notebook_with_variables(&variables)?
                    .unwrap();
                let stage = &stages[0];
                assert!(stage.requires_mod_admission());
                assert!(
                    expression(&target)?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await
                        .is_err()
                );
                assert!(!store.snapshot()?.row(&target)?.permitted);
                let permit = OperationAuthorizationPermitDetails {
                    pipeline_match: None,
                    resource_grants: Vec::new(),
                    granted_by: None,
                    review_tx_id: None,
                    delegatable: false,
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: stage.operation_name.clone(),
                    granted_at: Timestamp::now(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: Some(1),
                    scope: OperationAuthorizationScope::GlobalForOrigin(origin),
                    argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                        stage.canonical_arguments.clone().unwrap(),
                    ),
                    approved_subspace_snapshot: stage.subspace_snapshot(),
                    rule_id: None,
                    note: None,
                };
                let permit_id = permit.permit_id;
                let mut remembered = permit.clone();
                remembered.permit_id = OperationAuthorizationPermitDetails::new_permit_id();
                remembered.max_uses = None;
                log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                assert!(
                    expression(&key("account"))?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await
                        .is_err()
                );
                let prepared = expression(&target)?.prepare(&executor).await?;
                assert_eq!(log.usage_count(permit_id)?, 0);
                prepared.invoke(&executor).await?;
                assert!(store.snapshot()?.row(&target)?.active);
                assert_eq!(log.usage_count(permit_id)?, 1);
                assert!(
                    expression(&target)?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await
                        .is_err()
                );
                log.record_decision(OperationAuthorizationDecisionResponse::permit(remembered))?;
                for _ in 0..2 {
                    store.change(&[Change::Revoke(target.clone())])?;
                    expression(&target)?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await?;
                    assert!(store.snapshot()?.row(&target)?.active);
                }
                store.change(&[Change::Revoke(target.clone())])?;
                log.record_decision(OperationAuthorizationDecisionResponse::Deny(
                    cloud_terrastodon_execution::OperationAuthorizationDenyDetails {
                        decided_at: Timestamp::now(),
                        operation: stage.operation_name.clone(),
                        reason: "test explicit denial".into(),
                        scope: OperationAuthorizationScope::GlobalForOrigin(origin),
                        rule_id: None,
                        rule_definition: None,
                    },
                ))?;
                assert!(
                    expression(&target)?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await
                        .is_err()
                );
                assert!(!store.snapshot()?.row(&target)?.permitted);
            }
            Ok(())
        })
        .await
}

use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
struct Policy(Decision);
impl OperationAuthorizationPolicy for Policy {
    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, Decision> {
        self.preview(request)
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, Decision> {
        Box::pin(async {
            Ok(if request.operation.starts_with("ctmp/") {
                self.0.clone()
            } else {
                Decision::Abstain
            })
        })
    }
}

async fn serve_ollama_reply(
    listener: tokio::net::TcpListener,
    transcript: &'static str,
) -> Result<()> {
    use tokio::io::AsyncBufReadExt;
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::io::BufReader;
    for endpoint in ["GET /api/tags", "POST /api/chat"] {
        let (mut socket, _) = listener.accept().await?;
        let mut reader = BufReader::new(&mut socket);
        let mut line = String::new();
        reader.read_line(&mut line).await?;
        assert!(line.starts_with(endpoint), "{line}");
        let mut size = 0_usize;
        loop {
            line.clear();
            if reader.read_line(&mut line).await? == 0 || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                size = value.trim().parse()?;
            }
        }
        let reply = if endpoint.starts_with("GET") {
            r#"{"models":[{"model":"demo:latest","name":"demo:latest","digest":"demo","modified_at":"2026-12-13T00:00:00Z","size":42}]}"#
        } else {
            let mut body = vec![0; size];
            reader.read_exact(&mut body).await?;
            let request = String::from_utf8(body)?;
            assert!(
                request.contains(transcript) && request.contains("One sentence"),
                "{request}"
            );
            r#"{"model":"demo:latest","created_at":"2026-12-13T00:00:00Z","message":{"role":"assistant","content":"Hi | echo still-text"},"done":true}"#
        };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
        socket.write_all(response.as_bytes()).await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires freshly packaged CTMP audio providers"]
async fn admitted_companion_calls() -> Result<()> {
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "admitted_companion_calls",
                "--ignored",
                "--nocapture",
            ])
            .env("CTMP_CHILD_TEST", root.path())
            .env("CLOUD_TERRASTODON_PROFILE", root.path())
            .env("CTMP_HOME", root.path().join("mods"))
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    assert_isolated()?;
    use_host_catalogue();

    let root = std::path::PathBuf::from(std::env::var("CTMP_COMPANIONS")?);
    let store = mod_store()?;
    for name in ["teamy-tts", "teamy-transcriber"] {
        store.add(&root.join(name).join(format!("{name}.exe")), true, None)?;
    }
    let mut edits = vec![];
    for row in store.snapshot()?.rows {
        if matches!(
            row.id.as_str(),
            "shell" | "ollama" | "teamy-tts" | "teamy-transcriber"
        ) {
            edits.extend([Change::Permit(row.key.clone()), Change::Activate(row.key)]);
        }
    }
    store.change(&edits)?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let base = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::User);
            let parse = |source: &str| source.parse::<CloudTerrastodonShellExpression>();
            for source in [
                "teamy-transcriber help",
                "transcriber microphone help",
                "tts --help",
            ] {
                parse(source)?.prepare(&base).await?.invoke(&base).await?;
            }
            assert!(parse("tts say hello --api-key placeholder")
                .and_then(|expr| expr.review_notebook_with_variables(&ShellVariables::default()))
                .is_err());
            for source in [
                "teamy-tts say \"hello\"",
                "teamy-transcriber microphone transcribe words",
                "tts say help",
            ] {
                let stages = parse(source)?
                    .review_notebook_with_variables(&ShellVariables::default())?
                    .unwrap();
                assert!(stages[0].operation_name.starts_with("ctmp/"));
                if source.contains("microphone") {
                    assert!(!stages[0].arguments.contains_key("duration_ms"));
                }
                assert!(
                    parse(source)?
                        .prepare(&base)
                        .await?
                        .invoke(&base)
                        .await
                        .is_err()
                );
            }
            for search in ["find", "rg"] {
                let results = parse(&format!("help list --short | {search} OLLAMA"))?
                    .prepare(&base)
                    .await?
                    .invoke(&base)
                    .await?;
                let names = results.peek_facet().unwrap().get::<Vec<String>>()?;
                assert!(names.iter().any(|name| name == "ollama run"));
                assert!(names.iter().all(|name| name.contains("ollama")));
            }
            let mut variables = ShellVariables::default();
            let capture = "$heard = transcriber microphone transcribe words --duration-ms 8000";
            let stages = parse(capture)?.review_notebook_with_variables(&variables)?.unwrap();
            assert!(stages[0].arguments["duration_ms"].contains("8000"));
            type TextResult = std::result::Result<String, String>;
            let stream_type = "Vec<Result<String, String>>";
            for (source, expected) in [
                ("transcriber microphone transcribe words", stream_type),
                ("transcriber microphone transcribe words --duration-ms 8000", stream_type),
                ("transcriber microphone transcribe phonemes", stream_type),
                ("transcriber microphone transcribe words | ?", "Vec<String>"),
                ("tts say hello", "Result<String, String>"),
                ("tts say hello | try", "String"),
            ] {
                let plan = parse(&format!("{source} | shape"))?
                    .prepare_notebook_with_variables(&base, Some(&variables), false)
                    .await?;
                assert!(!plan.stages()[0].will_execute);
                let output = plan.invoke_with_variables_mut(&base, &mut variables).await?;
                let types = output.peek_facet().unwrap().get::<Vec<cloud_terrastodon_shell::ShellShapeType>>()?;
                assert_eq!(types[0].type_name, expected, "{source}");
            }
            let transcript = "Hello | echo not-a-command";
            variables.set("prompts", cloud_terrastodon_app::CliOutput::facet(vec![transcript.to_owned()]))?;
            for stage in ["$_ | ollama run demo", "ollama run demo", "$_ | tts say", "tts say"] {
                let source = format!("$prompts | map {{ {stage} }} | select value | ? | shape");
                parse(&source)?.review_notebook_with_variables(&variables)?;
            }
            variables.set("numbers", cloud_terrastodon_app::CliOutput::facet(vec![1u32]))?;
            for stage in ["$_ | ollama run demo", "$_ | tts say"] {
                let source = format!("$numbers | map {{ {stage} }} | shape");
                assert!(parse(&source)?.review_notebook_with_variables(&variables).is_err(), "{source}");
            }
            let nested = parse("$prompts | map { $_ | tts say }")?
                .prepare_notebook_with_variables(&base, Some(&variables), false)
                .await?;
            let denied = nested.invoke_with_variables(&base, &variables).await.err().unwrap();
            assert!(format!("{denied:#}").contains("manual notebook run"), "{denied:#}");

            // Bind a dynamic text row as data even if it contains a shell operator.
            variables.set("dynamic", cloud_terrastodon_app::CliOutput::facet(vec![facet_value::Value::from(transcript)]))?;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let host = listener.local_addr()?;
            let server = tokio::spawn(serve_ollama_reply(listener, transcript));
            let source = format!(r#"$dynamic | map {{ $_ | ollama run demo --host http://{host} --system "One sentence" }} | select value | ?"#);
            let output = parse(&source)?
                .prepare_notebook_with_variables(&base, Some(&variables), false).await?
                .invoke_with_variables(&base, &variables).await?;
            tokio::time::timeout(std::time::Duration::from_secs(10), server).await???;
            assert_eq!(output.peek_facet().unwrap().get::<Vec<facet_value::Value>>()?,
                &[facet_value::Value::from("Hi | echo still-text")]);
            variables.set(
                "heard",
                cloud_terrastodon_app::CliOutput::facet(transcript.to_owned()),
            )?;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let host = listener.local_addr()?;
            let server = tokio::spawn(serve_ollama_reply(listener, transcript));
            let draft = format!(
                r#"$reply = $heard | ollama run demo --host http://{host} --system "One sentence""#
            );
            parse(&draft)?.review_notebook_with_variables(&variables)?;
            let planned = parse(&draft)?
                .prepare_notebook_with_variables(&base, Some(&variables), false)
                .await?;
            planned
                .invoke_with_variables_mut(&base, &mut variables)
                .await?;
            tokio::time::timeout(std::time::Duration::from_secs(10), server).await???;
            assert_eq!(
                variables
                    .get("reply")
                    .unwrap()
                    .peek_facet()
                    .unwrap()
                    .get::<String>()?,
                "Hi | echo still-text"
            );
            let mut demo_variables = ShellVariables::default();
            demo_variables.set(
                "heard",
                cloud_terrastodon_app::CliOutput::facet(vec![TextResult::Ok(transcript.to_owned())]),
            )?;
            for key in ["reply", "replies"] {
                let entry = cloud_terrastodon_shell::ShellMappedEntry {
                    key: facet_value::Value::from(transcript),
                    value: facet_json::from_str(r#"{"Ok":"hello"}"#)?,
                    key_account: None,
                    key_shape: None,
                    value_shape: None,
                };
                demo_variables.set(key, cloud_terrastodon_app::CliOutput::facet(vec![entry]))?;
            }
            for json in [
                include_str!("../../ui_egui/assets/voice-reply.notebook.json"),
                include_str!("../../ui_egui/assets/live-voice.notebook.json"),
            ] {
                let demo: Vec<cloud_terrastodon_shell::ShellNotebookCell> = facet_json::from_str(json)?;
                cloud_terrastodon_shell::preflight_notebook(&demo)?;
                for cell in demo {
                    if let cloud_terrastodon_shell::ShellNotebookCell::Code(code) = cell {
                        parse(&code)?.review_notebook_with_variables(&demo_variables)?;
                    }
                }
            }
            let speak = "$reply | tts say --speed 0";
            let stages = parse(speak)?
                .review_notebook_with_variables(&variables)?
                .unwrap();
            assert_eq!(stages.len(), 2);
            assert!(stages[1].arguments["text"].contains("Hi | echo still-text"));
            assert!(
                parse("echo hello | tts say")?
                    .review_notebook_with_variables(&variables)
                    .is_err()
            );
            // Opt into a real muted Windows voice when available on the host.
            // Keep headless CI independent of installed voices and playback devices.
            for (source, reason) in [
                (speak, "finite positive"),
                ("tts say hello --speed 0", "finite positive"),
                (
                    "transcriber microphone transcribe words --phone-model-dir unused",
                    "requires phonemes",
                ),
            ]
            .into_iter()
            .chain(
                std::env::var_os("CTMP_TEST_WINDOWS_VOICE")
                    .map(|_| ("$reply | tts say --backend windows --volume 0", "")),
            ) {
                let stages = parse(source)?
                    .review_notebook_with_variables(&variables)?
                    .unwrap();
                let stage = stages.last().unwrap();
                let permit = OperationAuthorizationPermitDetails {
                    pipeline_match: None,
                    resource_grants: Vec::new(),
                    granted_by: None,
                    review_tx_id: None,delegatable:false,
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: stage.operation_name.clone(),
                    granted_at: Timestamp::now(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: None,
                    scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
                    argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                        stage.canonical_arguments.clone().unwrap(),
                    ),
                    approved_subspace_snapshot: stage.subspace_snapshot(),
                    rule_id: None,
                    note: None,
                };
                let approved =
                    base.with_authorization_policy(Arc::new(Policy(Decision::permit(permit))));
                let output = parse(source)?
                    .prepare_notebook_with_variables(&approved, Some(&variables), false)
                    .await?
                    .invoke_with_variables_mut(&approved, &mut variables)
                    .await?;
                let peek = output.peek_facet().unwrap();
                let outcome = if source.starts_with("transcriber") {
                    let rows = peek.get::<Vec<TextResult>>()?;
                    assert_eq!(rows.len(), 1);
                    &rows[0]
                } else {
                    peek.get::<TextResult>()?
                };
                if reason.is_empty() {
                    assert_eq!(outcome.as_deref(), Ok("Hi | echo still-text"));
                } else {
                    let error = outcome.as_ref().expect_err("invalid provider inputs must fail");
                    assert!(error.contains(reason), "{source} returned {error}");
                }
                if source == speak {
                    // A row must consume the same concrete text permit as a direct call.
                    let manual = approved.with_scope_context(
                        approved.scope_context().clone()
                            .with_notebook_id("voice")
                            .with_cell_id("speak")
                            .with_new_cell_run("fixture".to_owned()),
                    );
                    let mapped = "$phrases | map { $_ | tts say --speed 0 } | select value | match Err";
                    for (phrase, allowed) in [("Hi | echo still-text", true), ("changed", false)] {
                        variables.set("phrases", cloud_terrastodon_app::CliOutput::facet(vec![phrase.to_owned()]))?;
                        let result = parse(mapped)?
                            .prepare_notebook_with_variables(&manual, Some(&variables), false)
                            .await?
                            .invoke_with_variables(&manual, &variables).await;
                        if allowed {
                            let output = result?;
                            let errors = output.peek_facet().unwrap().get::<Vec<facet_value::Value>>()?;
                            assert_eq!(errors.len(), 1);
                            assert!(errors[0].as_string().unwrap().as_str().contains(reason));
                        } else {
                            let denied = result.expect_err("changed argument must be denied");
                            assert!(format!("{denied:#}").contains("does not match"), "{denied:#}");
                        }
                    }
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
#[ignore = "requires the packaged status-provider example"]
async fn authorized_vox() -> Result<()> {
    use cloud_terrastodon_ctmp_vox::Status;
    use cloud_terrastodon_execution::CallerPrincipal;
    let status = |out: &cloud_terrastodon_app::CliOutput| -> eyre::Result<Status> {
        Ok(facet_json::from_str(&facet_json::to_string(
            out.peek_facet().unwrap().get::<facet_value::Value>()?,
        )?)?)
    };
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "authorized_vox", "--ignored", "--nocapture"])
            .env("CTMP_CHILD_TEST", root.path())
            .env("CLOUD_TERRASTODON_PROFILE", root.path())
            .env("CTMP_HOME", root.path().join("mods"))
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    assert_isolated()?;
    use_host_catalogue();
    let dir = PathBuf::from(std::env::var("CTMP_CHILD_TEST")?);
    let exe = dir.join("status-provider.exe");
    fs::write(dir.join("ctmp-test-markers"), b"")?;
    fs::copy(
        PathBuf::from(std::env::var("CTMP_STAGED")?).join("status-provider.exe"),
        &exe,
    )?;
    let store = mod_store()?;
    store.add(&exe, true, None)?;
    let snapshot = store.snapshot()?;
    let key = |id: &str| {
        snapshot
            .rows
            .iter()
            .find(|r| r.id == id)
            .unwrap()
            .key
            .clone()
    };
    for id in ["shell", "probe"] {
        store.change(&[Change::Permit(key(id)), Change::Activate(key(id))])?;
    }
    let parse =
        |label: &str| format!("probe status {label}").parse::<CloudTerrastodonShellExpression>();
    let permit = |label: &str| -> Result<OperationAuthorizationPermitDetails> {
        let exp = parse(label)?;
        let stages = exp
            .review_notebook_with_variables(&ShellVariables::default())?
            .unwrap();
        let stage = &stages[0];
        Ok(OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: stage.operation_name.clone(),
            granted_at: Timestamp::now(),
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
            argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                stage.canonical_arguments.clone().unwrap(),
            ),
            approved_subspace_snapshot: stage.subspace_snapshot(),
            rule_id: None,
            note: None,
        })
    };
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let base = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::User);
            let policy = |d| base.with_authorization_policy(Arc::new(Policy(d)));
            let good = permit("ok")?;
            let mut expired = good.clone();
            expired.granted_at = Timestamp::UNIX_EPOCH;
            expired.grant_timespan = Some(jiff::Span::new().seconds(1));
            let mut stale = good.clone();
            stale.approved_subspace_snapshot.subspace = "stale".into();
            let mut other = good.clone();
            other.scope = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent);
            let denied = Decision::Deny(OperationAuthorizationDenyDetails {
                decided_at: Timestamp::now(),
                operation: good.operation.clone(),
                reason: "no".into(),
                scope: good.scope.clone(),
                rule_id: None,
                rule_definition: None,
            });
            for executor in [
                base.clone(),
                policy(Decision::Abstain),
                policy(denied),
                policy(Decision::permit(expired)),
                policy(Decision::permit(stale)),
                policy(Decision::permit(other)),
                policy(Decision::permit(permit("different")?)),
            ] {
                assert!(
                    parse("ok")?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await
                        .is_err()
                );
                assert!(!dir.join("started").exists());
            }
            let log = OperationAuthorizationDecisionLog::in_memory();
            let mut once = good.clone();
            once.max_uses = Some(1);
            log.record_decision(OperationAuthorizationDecisionResponse::permit(once))?;
            let guarded = base.with_authorization_policy(Arc::new(CommandProfilePolicy::new(
                CommandProfile::default(),
                vec![],
                log,
            )));
            let allowed = policy(Decision::permit(good));
            let result = parse("ok")?
                .prepare_read_only(&guarded, None)
                .await?
                .invoke(&guarded)
                .await?;
            let first = status(&result)?;
            assert!(first.ready);
            assert_eq!(first.calls, 1);
            assert!(
                parse("ok")?
                    .prepare(&guarded)
                    .await?
                    .invoke(&guarded)
                    .await
                    .is_err()
            );
            let second = parse("ok")?
                .prepare(&allowed)
                .await?
                .invoke(&allowed)
                .await?;
            let second = status(&second)?;
            assert_eq!(second.pid, first.pid);
            assert_eq!(second.calls, 2);
            let mut grant = permit("ok")?;
            grant.scope = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent);
            let agent = policy(Decision::permit(grant)).with_caller(CallerPrincipal::AgentChat {
                chat_id: "independent".into(),
            });
            let third = parse("ok")?.prepare(&agent).await?.invoke(&agent).await?;
            assert_eq!(status(&third)?.pid, first.pid);
            let projected = "probe status ok | select ready"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare(&allowed)
                .await?
                .invoke(&allowed)
                .await?;
            assert!(
                projected
                    .peek_facet()
                    .unwrap()
                    .get::<facet_value::Value>()?
                    .is_true()
            );
            let prepared = parse("ok")?.prepare(&allowed).await?;
            store.change(&[Change::Deactivate(key("probe"))])?;
            assert!(prepared.invoke(&allowed).await.is_err());
            store.change(&[Change::Activate(key("probe"))])?;
            fs::write(dir.join("stall"), "")?;
            let startup = parse("ok")?.prepare(&allowed).await?;
            let disable = async {
                while fs::read_to_string(dir.join("started"))? == first.pid.to_string() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                store.change(&[Change::Deactivate(key("probe"))])?;
                eyre::Ok(())
            };
            let (failed, disabled) = tokio::time::timeout(Duration::from_secs(10), async {
                tokio::join!(startup.invoke(&allowed), disable)
            })
            .await?;
            disabled?;
            assert!(failed.is_err());
            fs::remove_file(dir.join("stall"))?;
            store.change(&[Change::Activate(key("probe"))])?;
            fs::write(dir.join("mismatch"), "")?;
            let wrong = policy(Decision::permit(permit("private")?));
            let error = parse("private")?
                .prepare(&wrong)
                .await?
                .invoke(&wrong)
                .await
                .err()
                .unwrap();
            assert!(
                format!("{error:#}").contains("registration mismatch"),
                "{error:#}"
            );
            assert_eq!(fs::read_to_string(dir.join("invoked"))?, "ok");
            fs::rename(dir.join("mismatch"), dir.join("resolved"))?;
            let slow = policy(Decision::permit(permit("slow")?));
            let prepared = parse("slow")?.prepare(&slow).await?;
            let (token, work) = slow.cancellable_child_scope(move |executor| async move {
                prepared.invoke(&executor).await
            });
            let cancel = async {
                while fs::read_to_string(dir.join("invoked")).unwrap_or_default() != "slow" {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                token.request_cancel("cancel active status");
            };
            let (result, _) = tokio::time::timeout(Duration::from_secs(10), async {
                tokio::join!(work, cancel)
            })
            .await?;
            assert!(result.is_err());
            let recovered = parse("ok")?
                .prepare(&allowed)
                .await?
                .invoke(&allowed)
                .await?;
            assert_eq!(status(&recovered)?.calls, 1);
            let active = "probe status slow | background"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare(&slow)
                .await?;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let active = cloud_terrastodon_shell::with_stream_handler(
                move |output| {
                    tx.send(output.handle()).unwrap();
                },
                active.invoke(&slow),
            );
            let disable = async {
                while fs::read_to_string(dir.join("invoked"))? != "slow" {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let concurrent = parse("ok")?.prepare(&agent).await?.invoke(&agent).await?;
                assert_eq!(status(&concurrent)?.pid, status(&recovered)?.pid);
                store.change(&[Change::Deactivate(key("probe"))])?;
                eyre::Ok(())
            };
            let (_, disabled) = tokio::time::timeout(Duration::from_secs(10), async {
                tokio::join!(active, disable)
            })
            .await?;
            disabled?;
            let stream = rx.try_recv()?;
            let handle = stream.live_handle().unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                while !handle.descriptor().revoked {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await?;
            assert!(
                slow.live_handles()
                    .resolve_live(handle.handle_id())
                    .is_none()
            );
            store.change(&[Change::Activate(key("probe"))])?;
            let fresh = parse("ok")?
                .prepare(&allowed)
                .await?
                .invoke(&allowed)
                .await?;
            assert_ne!(status(&fresh)?.pid, status(&recovered)?.pid);
            Ok(())
        })
        .await
}
