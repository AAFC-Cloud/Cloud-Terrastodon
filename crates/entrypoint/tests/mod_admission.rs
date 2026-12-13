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
            .args(["--exact","live_notebook","--ignored","--nocapture"])
            .env("CTMP_CHILD_TEST","1")
            .env("CLOUD_TERRASTODON_PROFILE",root.path())
            .env("CTMP_HOME",root.path().join("mods"))
            .env("CTMP_TEST_LAUNCH_MARKER",&marker)
            .status()?;
        assert!(status.success());
        assert!(!marker.exists());
        return Ok(());
    }
    use_host_catalogue();
    let staged = PathBuf::from(std::env::var("CTMP_STAGED")?);
    let host = std::env::var("CTMP_HOST")?;
    let store = mod_store()?;
    for name in ["teamy-transcriber/teamy-transcriber.exe","teamy-tts/teamy-tts.exe","rain-gauge.exe"] {
        store.add(&staged.join(name),true,None)?;
    }
    let initial = store.snapshot()?;
    let key = |id: &str| initial.rows.iter().find(|r|r.id == id).unwrap().key.clone();
    let mut edits = vec![];
    for id in ["shell","teamy-tts","teamy-transcriber","rain-gauge"] {
        edits.extend([Change::Permit(key(id)),Change::Activate(key(id))]);
    }
    store.change(&edits)?;
    CancellationToken::new().with_async_scope(async |scope| {
        let executor = CloudTerrastodonExecutor::new(WorkCache::temporary()?,Arc::new(AnonymousAuthenticationProvider),scope);
        let mut variables = ShellVariables::default();
        for (source,expected) in [
            ("transcriber model show | select exists | shape","bool"),
            ("tts model show glados | select sample_rate_hz | shape","u32"),
            ("rain recent | select station | select code | shape","Vec<String>"),
            ("rain recent | select millimetres | shape","Vec<u32>"),
        ] {
            let plan = source.parse::<CloudTerrastodonShellExpression>()?.prepare_notebook_with_variables(&executor,Some(&variables),false).await?;
            assert!(!plan.stages()[0].will_execute);
            let result = plan.invoke_with_variables_mut(&executor,&mut variables).await?;
            assert_eq!(result.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?[0].type_name,expected);
        }
        for source in ["tts model show glados | select exists","transcriber model show | select sample_rate_hz","rain recent | select secret","rain recent | select local","rain reset | shape","tts model show"] {
            assert!(source.parse::<CloudTerrastodonShellExpression>().and_then(|expr| expr.review_notebook_with_variables(&variables)).is_err(),"{source}");
        }
        for (action,visible) in [("deactivate",false),("activate",true)] {
            let result = Command::new(&host).args(["mod",action,&key("rain-gauge")]).output()?;
            assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
            let help = "help list --short".parse::<CloudTerrastodonShellExpression>()?.prepare_notebook_with_variables(&executor,Some(&variables),false).await?.invoke_with_variables_mut(&executor,&mut variables).await?;
            let paths = help.peek_facet().unwrap().get::<Vec<String>>()?;
            assert_eq!(paths.iter().any(|p|p=="rain-gauge recent"),visible);
            assert_eq!(AgentShellCommand::discover(&CloudTerrastodonShellContext::agent_chat(true,false),true)?.iter().any(|(p,_)|p=="rain-gauge recent"),visible);
        }
        Ok(())
    }).await
}

#[tokio::test]
async fn exact_management_grants() -> Result<()> {
    // A fresh process owns both the CLI registration and the isolated profile.
    if std::env::var_os("CTMP_CHILD_TEST").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact","exact_management_grants","--nocapture"])
            .env("CTMP_CHILD_TEST","1")
            .env("CLOUD_TERRASTODON_PROFILE",root.path())
            .env("CTMP_HOME",root.path().join("mods"))
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let _ = std::any::TypeId::of::<Cli>();
    use_host_catalogue();
    let store = mod_store()?;
    let initial = store.snapshot()?;
    let key = |id: &str| initial.rows.iter().find(|r|r.id == id).unwrap().key.clone();
    assert!(initial.rows.iter().all(|row| !row.permitted));
    let Err(error) = "help list".parse::<CloudTerrastodonShellExpression>() else {panic!("shell must be disabled")};
    assert!(format!("{error:#}").contains("shell mod is disabled"));
    for id in ["shell","cloud-terrastodon"] {
        store.change(&[Change::Permit(key(id)),Change::Activate(key(id))])?;
    }
    CancellationToken::new().with_async_scope(async |scope| {
        let base = CloudTerrastodonExecutor::new(WorkCache::temporary()?,Arc::new(AnonymousAuthenticationProvider),scope);
        let variables = ShellVariables::default();
        for (origin,id) in [(ExecutionOrigin::User,"azure"),(ExecutionOrigin::Agent,"source")] {
            let target = key(id);
            let expression = |key:&str| format!("mod permit --activate {key}").parse::<CloudTerrastodonShellExpression>();
            let log = OperationAuthorizationDecisionLog::in_memory();
            let mut executor = base.with_origin(origin);
            executor = match origin {
                ExecutionOrigin::User => executor.with_authorization_policy(Arc::new(CommandProfilePolicy::new(CommandProfile::strict_ask()?,vec![],log.clone()))),
                ExecutionOrigin::Agent => executor.with_authorization_policy(Arc::new(ShellRuleEngine::new(vec![]).with_decision_log(log.clone()))),
            };
            let stages = expression(&target)?.review_notebook_with_variables(&variables)?.unwrap();
            let stage = &stages[0];
            assert!(stage.requires_mod_admission());
            assert!(expression(&target)?.prepare(&executor).await?.invoke(&executor).await.is_err());
            assert!(!store.snapshot()?.row(&target)?.permitted);
            let permit = OperationAuthorizationPermitDetails {
                permit_id:OperationAuthorizationPermitDetails::new_permit_id(),
                operation:stage.operation_name.clone(),
                granted_at:Timestamp::now(),grant_timespan:None,execution_timeout:None,max_uses:Some(1),
                scope:OperationAuthorizationScope::GlobalForOrigin(origin),
                argument_match:OperationAuthorizationArgumentMatch::StructurallyEquivalent(stage.canonical_arguments.clone().unwrap()),
                approved_subspace_snapshot:stage.subspace_snapshot(), rule_id:None,note:None
            };
            let permit_id = permit.permit_id;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
            assert!(expression(&key("account"))?.prepare(&executor).await?.invoke(&executor).await.is_err());
            let prepared = expression(&target)?.prepare(&executor).await?;
            assert_eq!(log.usage_count(permit_id)?,0);
            prepared.invoke(&executor).await?;
            assert!(store.snapshot()?.row(&target)?.active);
            assert_eq!(log.usage_count(permit_id)?,1);
            assert!(expression(&target)?.prepare(&executor).await?.invoke(&executor).await.is_err());
        }
        Ok(())
    }).await
}
