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
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfilePolicy;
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
    use cloud_terrastodon_shell::AgentShellCommand;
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
    use cloud_terrastodon_shell::OperationAddress;
    let destinations = OperationAddress::destinations(&store.snapshot()?);
    let (id, _, _, address) = &destinations[0];
    assert_eq!(*id, format!("{}/readings", key("rain-gauge")));
    address.resolve()?;
    "ct az resource-group list | table --filter location=canadacentral --sort name --descending"
        .parse::<OperationAddress>()?
        .resolve()?;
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
                "rain recent | select secret",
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

#[tokio::test]
async fn exact_management_grants() -> Result<()> {
    // A fresh process owns both the CLI registration and the isolated profile.
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "exact_management_grants", "--nocapture"])
            .env("CTMP_CHILD_TEST", root.path())
            .env("CLOUD_TERRASTODON_PROFILE", root.path())
            .env("CTMP_HOME", root.path().join("mods"))
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let _ = std::any::TypeId::of::<Cli>();
    assert_isolated()?;
    use_host_catalogue();
    let store = mod_store()?;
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
    for id in ["shell", "cloud-terrastodon"] {
        store.change(&[Change::Permit(key(id)), Change::Activate(key(id))])?;
    }
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let base = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let variables = ShellVariables::default();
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
                    ExecutionOrigin::User => {
                        executor.with_authorization_policy(Arc::new(CommandProfilePolicy::new(
                            CommandProfile::strict_ask()?,
                            vec![],
                            log.clone(),
                        )))
                    }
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

#[tokio::test]
#[ignore = "requires the packaged status-provider example"]
async fn authorized_vox() -> Result<()> {
    use cloud_terrastodon_ctmp_vox::Status;
    use cloud_terrastodon_execution::{
        ExecutionFuture, OperationAuthorizationDecision as Decision,
        OperationAuthorizationDecisionRequest, OperationAuthorizationDenyDetails,
        OperationAuthorizationPolicy,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;
    struct Policy(Decision);
    impl OperationAuthorizationPolicy for Policy {
        fn evaluate<'a>(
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
                CommandProfile::strict_ask()?,
                vec![],
                log,
            )));
            let allowed = policy(Decision::permit(good));
            let result = parse("ok")?
                .prepare_read_only(&guarded, None)
                .await?
                .invoke(&guarded)
                .await?;
            let first = result.peek_facet().unwrap().get::<Status>()?.clone();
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
            let second = second.peek_facet().unwrap().get::<Status>()?;
            assert_eq!(second.pid, first.pid);
            assert_eq!(second.calls, 2);
            let projected = "probe status ok | select ready"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare(&allowed)
                .await?
                .invoke(&allowed)
                .await?;
            assert!(*projected.peek_facet().unwrap().get::<bool>()?);
            let prepared = parse("ok")?.prepare(&allowed).await?;
            store.change(&[Change::Deactivate(key("probe"))])?;
            assert!(prepared.invoke(&allowed).await.is_err());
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
            assert_eq!(recovered.peek_facet().unwrap().get::<Status>()?.calls, 1);
            Ok(())
        })
        .await
}
