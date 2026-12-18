use crate::CloudTerrastodonShellExpression as Expression;
use crate::ShellPipelineShape;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_stream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::AttenuatedLiveHandle;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleId;
use cloud_terrastodon_execution::ResourceCapabilityRight::Read;
use cloud_terrastodon_execution::ResourceCapabilityRight::Write;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use eyre::Result;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;

#[derive(Default)]
struct TestLiveHandle {
    id: LiveHandleId,
    dropped: Arc<AtomicBool>,
    revoked: AtomicBool,
}
impl Drop for TestLiveHandle {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
    }
}
impl LiveHandle for TestLiveHandle {
    fn handle_id(&self) -> LiveHandleId {
        self.id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        let revoked = self.revoked.load(Ordering::Acquire);
        ResourceDescriptor {
            kind: ResourceKind::LiveFileHandle,
            id: "fixture".into(),
            owner: CallerPrincipal::Human,
            live_handle_id: Some(self.id),
            generation: u64::from(revoked),
            rights: vec![Read, Write],
            required_rights: vec![Read],
            revoked,
            label: None,
        }
    }
    fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }
    fn receipt_summary(&self) -> String {
        "fixture".into()
    }
}
struct Renderer;
impl CliOutputValue for Renderer {
    fn write_to(
        &self,
        _: OutputFormat,
        _: &mut dyn std::io::Write,
        _: &CancellationScope,
    ) -> Result<()> {
        Ok(())
    }
}
fn executor(scope: CancellationScope) -> Result<CloudTerrastodonExecutor> {
    Ok(CloudTerrastodonExecutor::new(
        WorkCache::temporary()?,
        Arc::new(AnonymousAuthenticationProvider),
        scope,
    )
    .with_origin(ExecutionOrigin::User))
}
#[tokio::test]
async fn receipts_survive_pop_unset_and_error_unwind() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let exec = executor(scope)?;
            for (source, fails) in [
                ("scope push; var set h; scope pop", false),
                ("var set h; var unset h", false),
                ("scope push; var set h; var show missing; scope pop", true),
            ] {
                let mut vars = ShellVariables::default();
                let results = ShellToolResults::default();
                let handle = Arc::new(TestLiveHandle::default());
                let dropped = handle.dropped.clone();
                let value = CliOutput::from_live_handle(Renderer, handle);
                let index = results.insert(value.clone_value())?;
                let mut expr = source.parse::<Expression>()?;
                if source.starts_with("scope") {
                    expr.following_statements[0] =
                        "var set h".parse::<Expression>()?.with_input(Some(value));
                } else {
                    expr = expr.with_input(Some(value));
                }
                let result = expr
                    .prepare(&exec)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await;
                assert_eq!(result.is_err(), fails);
                if let Err(error) = result {
                    assert!(format!("{error:#}").contains("missing"), "{error:#}");
                }
                assert_eq!(vars.depth(), 0);
                assert!(vars.get("h").is_none());
                assert!(dropped.load(Ordering::Acquire));
                assert!(results.get(index)?.historical_receipt().is_some());
            }
            eyre::Ok(())
        })
        .await
}
#[tokio::test]
async fn lexical_preparation_and_branch_writes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let exec = executor(scope)?;
            for source in [
                "scope pop",
                "scope push",
                "var unset x; $x",
                "scope push; $x = 2; scope pop; var show x",
                "if { echo true } { scope push }",
            ] {
                assert!(
                    source.parse::<Expression>()?.prepare(&exec).await.is_err(),
                    "{source}"
                );
            }
            let mut vars = ShellVariables::default();
            for (source, want) in [
                ("$x = 1; scope push; $x = 2; scope pop; $x", "1"),
                (
                    r#"if { echo true } { var set kept "yes" }; $kept"#,
                    r#""yes""#,
                ),
            ] {
                let result = source
                    .parse::<Expression>()?
                    .prepare(&exec)
                    .await?
                    .invoke_with_variables_mut(&exec, &mut vars)
                    .await?;
                assert_eq!(
                    facet_json::to_string(&facet_value::peek_to_value(
                        result.peek_facet().unwrap()
                    )?)?,
                    want
                );
            }
            vars.set("foo", CliOutput::facet(true))?;
            let plan = r#"var unset "  foo  ""#.parse::<Expression>()?.prepare(&exec).await?;
            let ShellExecutionPlan::Pipeline {
                output_shape: Some(ShellPipelineShape::Reflected { value, .. }),
                ..
            } = &plan.execution
            else {
                eyre::bail!("missing reflected output");
            };
            assert!(value.is_type::<bool>());
            let output = plan.invoke_with_variables_mut(&exec, &mut vars).await?;
            assert!(*output.peek_facet().unwrap().get::<bool>()?);
            assert!(vars.get("foo").is_none());
            "if { echo true } { var unset kept }"
                .parse::<Expression>()?
                .prepare(&exec)
                .await?
                .invoke_with_variables_mut(&exec, &mut vars)
                .await?;
            assert!(vars.get("kept").is_none());
            eyre::Ok(())
        })
        .await
}
#[tokio::test]
async fn executor_checks_live_rights_and_parent_revocation() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let exec = executor(scope)?;
            let registry = exec.live_handles();
            let root: Arc<dyn LiveHandle> = Arc::new(TestLiveHandle::default());
            let id = root.handle_id();
            registry.register(&root);
            let child: Arc<dyn LiveHandle> =
                AttenuatedLiveHandle::try_attenuate(root.clone(), vec![Read])?;
            assert!(AttenuatedLiveHandle::try_attenuate(child.clone(), vec![Write]).is_err());
            let mut req = "echo".parse::<Expression>()?.review_stages(None)?[0]
                .to_decision_request(exec.origin(), Default::default());
            req.resources.push(registry.register(&child));
            exec.evaluate_authorization_request(&req).await?;
            req.resources[0].required_rights = vec![Write];
            req.resources[0].rights.push(Write);
            assert!(exec.evaluate_authorization_request(&req).await.is_err());
            req.resources[0] = child.descriptor();
            req.resources[0].generation += 1;
            assert!(exec.evaluate_authorization_request(&req).await.is_err());
            req.resources[0] = child.descriptor();
            assert!(registry.revoke_producer(&root));
            assert!(root.descriptor().revoked);
            assert_eq!(registry.lookup(id).unwrap().generation, 1);
            assert!(registry.resolve_live(id).is_none());
            assert!(registry.resolve_live(child.handle_id()).is_none());
            assert!(exec.evaluate_authorization_request(&req).await.is_err());
            let other: Arc<dyn LiveHandle> = Arc::new(TestLiveHandle::default());
            req.resources[0] = other.descriptor();
            assert!(exec.evaluate_authorization_request(&req).await.is_err());
            registry.register(&other);
            exec.evaluate_authorization_request(&req).await?;
            drop(other);
            assert!(exec.evaluate_authorization_request(&req).await.is_err());
            eyre::Ok(())
        })
        .await
}
#[tokio::test]
async fn registry_revocation_cancels_producer() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let exec = executor(scope)?;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<CliOutput>();
            shell_stream::with_stream_handler(
                move |output| tx.send(output.handle()).unwrap(),
                shell_stream::run(
                    &exec,
                    exec.caller().clone(),
                    Default::default(),
                    "fixture".into(),
                    None,
                    move |child| {
                        Box::pin(async move {
                            let value = rx.recv().await.unwrap();
                            let id = value.live_handle().unwrap().handle_id();
                            assert!(child.revoke_owned_handle(id));
                            assert!(child.cancellation().is_cancelled());
                            Ok(CliOutput::none())
                        })
                    },
                ),
            )
            .await?;
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn dropping_pending_scope_releases_only_local_owners() -> Result<()> {
    use crate::shell_scope_guard::ShellScopeGuard;
    use crate::shell_variable_access::ShellVariableAccess;

    let mut vars = ShellVariables::default();
    vars.push_scope();
    vars.set("outer", CliOutput::facet(true))?;
    let handle = Arc::new(TestLiveHandle::default());
    let dropped = handle.dropped.clone();
    tokio::select! {
        biased;
        result = async {
            let mut guard = ShellScopeGuard::new(ShellVariableAccess::Writable(&mut vars));
            let local = guard.access.write().unwrap();
            local.push_scope();
            local.set("h", CliOutput::from_live_handle(Renderer, handle))?;
            std::future::pending::<Result<()>>().await
        } => result?,
        () = std::future::ready(()) => {}
    }
    assert_eq!(vars.depth(), 1);
    assert!(vars.get("outer").is_some());
    assert!(dropped.load(Ordering::Acquire));
    Ok(())
}

#[tokio::test]
async fn missing_dependency_precedes_an_independent_workspace_write() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let exec = executor(scope)?;
            let mut vars = ShellVariables::default();
            let source = "var set changed 1; var show required";
            let prepare = || source.parse::<Expression>();
            let prepared = prepare()?.prepare(&exec).await?;
            let error = prepared
                .invoke_with_variables_mut(&exec, &mut vars)
                .await
                .unwrap_err();
            assert!(format!("{error:#}").contains("required"));
            assert!(vars.get("changed").is_none());
            vars.set("required", CliOutput::facet(true))?;
            let result = prepare()?
                .prepare(&exec)
                .await?
                .invoke_with_variables_mut(&exec, &mut vars)
                .await?;
            assert!(*result.peek_facet().unwrap().get::<bool>()?);
            assert_eq!(vars.iter().filter(|(n, _)| *n == "changed").count(), 1);
            for source in [
                "if { echo yes } { missing-command }",
                "if { echo yes } { var show absent }",
            ] {
                let expression = source.parse::<Expression>()?;
                assert!(
                    expression
                        .prepare_notebook_with_variables(&exec, Some(&vars), false)
                        .await
                        .is_err()
                );
            }
            let deep = format!(
                "{}echo x{}",
                "if { value true } { ".repeat(128),
                " }".repeat(128)
            );
            assert!(
                deep.parse::<Expression>()
                    .err()
                    .is_some_and(|e| format!("{e:#}").contains("nesting limit"))
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn nested_leases_cannot_be_used_as_owner_or_revoked_by_the_reader() -> Result<()> {
    #[derive(facet::Facet)]
    #[repr(u8)]
    enum Payload {
        Rows(Vec<Option<ResourceDescriptor>>),
    }
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let owner = executor(scope)?;
            let handle: Arc<dyn LiveHandle> = Arc::new(TestLiveHandle::default());
            let descriptor = owner.live_handles().register(&handle);
            let mut stale = descriptor.clone();
            stale.generation += 1;
            let agent = owner.clone().with_caller(CallerPrincipal::AgentChat {
                chat_id: "fixture".into(),
            });
            let attempted = agent
                .clone()
                .with_caller(CallerPrincipal::Human)
                .with_origin(ExecutionOrigin::User);
            assert_eq!(attempted.caller(), agent.caller());
            assert!(!attempted.revoke_owned_handle(handle.handle_id()));
            for resource in [descriptor, stale] {
                let payload = Payload::Rows(vec![None, Some(resource.clone())]);
                let Payload::Rows(rows) = &payload;
                assert_eq!(rows[1].as_ref(), Some(&resource));
                let value = CliOutput::facet(payload);
                let mut stage = "echo".parse::<Expression>()?.review_stages(None)?.remove(0);
                stage.bind_metadata(
                    &agent,
                    &value,
                    crate::stream_consumption::StreamConsumption::Forward,
                )?;
                let request = stage.decision_for_executor(&agent);
                assert_eq!(
                    request.referenced_resources().collect::<Vec<_>>(),
                    [&resource]
                );
                assert!(
                    agent
                        .evaluate_authorization_request(&request)
                        .await
                        .is_err()
                );
                let request = stage.decision_for_executor(&owner);
                assert_eq!(
                    owner.evaluate_authorization_request(&request).await.is_ok(),
                    resource.generation == 0
                );
            }
            eyre::Ok(())
        })
        .await
}
