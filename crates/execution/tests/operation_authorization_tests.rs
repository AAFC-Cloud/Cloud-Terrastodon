#![cfg(test)]

use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationDenied;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_execution::operation_snapshot;
use cloud_terrastodon_registry::ActionSpace;
use cloud_terrastodon_registry::ActionSubspace;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::CONTRACT_REGISTRATION_POINTS;
use cloud_terrastodon_registry::ContractRegistration;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::RegistrationSite;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;
use jiff::ToSpan;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationToken;
use uuid::Uuid;

macro_rules! register_test_operation {
    ($op:ty) => {
        const _: () = {
            fn action_space() -> Result<&'static ActionSpace> {
                static SPACE: LazyLock<Result<ActionSpace>> = LazyLock::new(|| {
                    ActionSpace::build::<<$op as Operation>::Subspace>(
                        <$op as Operation>::OPERATION_SHAPE,
                        <$op as Operation>::subspace_spec,
                    )
                });
                SPACE.as_ref().map_err(|error| eyre::eyre!("{error:#}"))
            }

            #[cloud_terrastodon_execution::__linkme::distributed_slice(
                CONTRACT_REGISTRATION_POINTS
            )]
            #[linkme(crate = cloud_terrastodon_execution::__linkme)]
            static OPERATION: ContractRegistration = ContractRegistration::of::<$op, _>(
                &RegisteredOperation::new(
                    <$op as Operation>::OPERATION_SHAPE,
                    <<$op as Operation>::Output as Facet<'static>>::SHAPE,
                    action_space,
                    &(),
                ),
                RegistrationSite::new(file!(), line!()),
            );
        };
    };
}

#[derive(Debug, Clone, Facet)]
struct GrandchildReadOp {
    label: String,
}

impl Operation for GrandchildReadOp {
    type Subspace = SingleActionSubspace;
    type Output = String;
    type Error = eyre::Report;
    const OPERATION_SHAPE: &'static Shape = <Self as Facet>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { Ok(format!("grandchild:{}", self.label)) })
    }
}

cloud_terrastodon_registry::register_thing!(GrandchildReadOp);
register_test_operation!(GrandchildReadOp);

#[derive(Debug, Clone, Facet)]
struct ChildReadOp {
    label: String,
    call_undeclared_child: bool,
}

impl Operation for ChildReadOp {
    type Subspace = SingleActionSubspace;
    type Output = String;
    type Error = eyre::Report;
    const OPERATION_SHAPE: &'static Shape = <Self as Facet>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec {
            direct_effects: &[Effect::Read],
            possible_children: vec![action_subspace_ref::<GrandchildReadOp>(
                SingleActionSubspace::Default,
            )],
        }
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            if self.call_undeclared_child {
                UndeclaredOp {}.execute(&executor).await?;
            }
            GrandchildReadOp { label: self.label }
                .execute(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(ChildReadOp);
register_test_operation!(ChildReadOp);

#[derive(Debug, Clone, Facet)]
struct UndeclaredOp {}

impl Operation for UndeclaredOp {
    type Subspace = SingleActionSubspace;
    type Output = ();
    type Error = eyre::Report;
    const OPERATION_SHAPE: &'static Shape = <Self as Facet>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async { Ok(()) })
    }
}

cloud_terrastodon_registry::register_thing!(UndeclaredOp);
register_test_operation!(UndeclaredOp);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
enum CompositeSubspace {
    ReadOnly,
    Write,
}

impl ActionSubspace for CompositeSubspace {}
cloud_terrastodon_registry::register_thing!(CompositeSubspace);

#[derive(Debug, Clone, Facet)]
struct CompositeParentOp {
    write: bool,
    label: String,
    call_undeclared_child: bool,
    sleep_ms: u64,
}

impl Operation for CompositeParentOp {
    type Subspace = CompositeSubspace;
    type Output = String;
    type Error = eyre::Report;
    const OPERATION_SHAPE: &'static Shape = <Self as Facet>::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.write {
            CompositeSubspace::Write
        } else {
            CompositeSubspace::ReadOnly
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            CompositeSubspace::ReadOnly => ActionSubspaceSpec {
                direct_effects: &[],
                possible_children: vec![action_subspace_ref::<ChildReadOp>(
                    SingleActionSubspace::Default,
                )],
            },
            CompositeSubspace::Write => ActionSubspaceSpec {
                direct_effects: &[Effect::Write],
                possible_children: vec![action_subspace_ref::<ChildReadOp>(
                    SingleActionSubspace::Default,
                )],
            },
        }
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            if self.sleep_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.sleep_ms)).await;
                executor.cancellation().bail_if_cancelled()?;
            }
            ChildReadOp {
                label: self.label,
                call_undeclared_child: self.call_undeclared_child,
            }
            .execute(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(CompositeParentOp);
register_test_operation!(CompositeParentOp);

fn permit_for_op(
    operation: &CompositeParentOp,
    scope: OperationAuthorizationScope,
    grant_timespan: Option<jiff::Span>,
    execution_timeout: Option<Duration>,
    max_uses: Option<u64>,
) -> Result<OperationAuthorizationPermitDetails> {
    Ok(OperationAuthorizationPermitDetails {
        pipeline_match: None,
        resource_grants: Vec::new(),
        granted_by: None,
        review_tx_id: None,
        delegatable: false,
        permit_id: Uuid::new_v4(),
        operation: canonical_operation_name(CompositeParentOp::OPERATION_SHAPE),
        granted_at: Timestamp::now(),
        grant_timespan,
        execution_timeout,
        max_uses,
        scope,
        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
        approved_subspace_snapshot: operation_snapshot(operation)?,
        rule_id: None,
        note: None,
    })
}

#[tokio::test]
async fn read_only_subshell_attenuates_parent_write_permit_and_cannot_be_widened() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let write_op = CompositeParentOp {
                write: true,
                label: "alpha".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };
            let read_op = CompositeParentOp {
                write: false,
                label: "alpha".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                permit_for_op(
                    &write_op,
                    OperationAuthorizationScope::Global,
                    None,
                    None,
                    None,
                )?,
            ))?;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                permit_for_op(
                    &read_op,
                    OperationAuthorizationScope::Global,
                    None,
                    None,
                    None,
                )?,
            ))?;

            let parent = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_authorization_policy(Arc::new(log));

            // Parent can run writes.
            let output = write_op.clone().execute(&parent).await?;
            assert_eq!(output, "grandchild:alpha");

            // Read-only subshell narrows the parent: read succeeds, write is denied.
            let read_only = parent.with_read_only_policy();
            assert_eq!(
                read_op.clone().execute(&read_only).await?,
                "grandchild:alpha"
            );
            let denied = write_op.clone().execute(&read_only).await.unwrap_err();
            assert!(
                denied.downcast_ref::<InvocationDenied>().is_some(),
                "{denied:#}"
            );

            // Even if a deeper child attaches a permissive policy, parent's ReadOnly denial still wins.
            struct AlwaysPermit;
            impl OperationAuthorizationPolicy for AlwaysPermit {
                fn evaluate<'a>(
                    &'a self,
                    request: &'a OperationAuthorizationDecisionRequest,
                ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                    self.preview(request)
                }

                fn preview<'a>(
                    &'a self,
                    _request: &'a OperationAuthorizationDecisionRequest,
                ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                    Box::pin(async { Ok(OperationAuthorizationDecision::Abstain) })
                }
            }
            let attempted_widen = read_only.with_authorization_policy(Arc::new(AlwaysPermit));
            let still_denied = write_op.execute(&attempted_widen).await.unwrap_err();
            assert!(
                still_denied.downcast_ref::<InvocationDenied>().is_some(),
                "{still_denied:#}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn execution_timeout_cancels_runaway_operation_via_teamy_cancellation() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let op = CompositeParentOp {
                write: false,
                label: "slow".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 5_000,
            };
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                permit_for_op(
                    &op,
                    OperationAuthorizationScope::Global,
                    None,
                    Some(Duration::from_millis(60)),
                    None,
                )?,
            ))?;

            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_authorization_policy(Arc::new(log));

            let error = op.execute(&executor).await.unwrap_err();
            let cancellation = error
                .downcast_ref::<CancellationError>()
                .expect("timeout should cancel via CancellationError");
            assert!(
                cancellation
                    .to_string()
                    .contains("exceeded authorized execution timeout"),
                "{cancellation}"
            );

            // A fast operation under the same permit finishes cleanly.
            let fast_op = CompositeParentOp {
                write: false,
                label: "fast".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };
            assert_eq!(fast_op.execute(&executor).await?, "grandchild:fast");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn max_uses_and_nested_child_snapshot_reuse_enforce_budgets_and_block_undeclared_children()
-> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let op = CompositeParentOp {
                write: false,
                label: "once".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };
            let permit = permit_for_op(
                &op,
                OperationAuthorizationScope::Thread("thread-42".to_owned()),
                Some(8.hours()),
                None,
                Some(1),
            )?;
            let permit_id = permit.permit_id;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;

            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_scope_context(
                OperationAuthorizationScopeContext::default().with_thread_id("thread-42"),
            )
            .with_authorization_policy(Arc::new(log.clone()));

            // Legacy thread grants are agent-only. A human attempt must leave the budget intact.
            let rejected = op.clone().execute(&executor).await.unwrap_err();
            assert!(rejected.downcast_ref::<InvocationDenied>().is_some());
            assert_eq!(log.usage_count(permit_id)?, 0);
            let executor =
                executor.with_origin(cloud_terrastodon_execution::ExecutionOrigin::Agent);

            // Single top-level execution reuses the parent permit across ChildReadOp -> GrandchildReadOp.
            let output = op.clone().execute(&executor).await?;
            assert_eq!(output, "grandchild:once");
            assert_eq!(log.usage_count(permit_id)?, 1);

            // Second call exceeds max_uses = 1 and fails closed.
            let exhausted = op.execute(&executor).await.unwrap_err();
            let denied = exhausted
                .downcast_ref::<InvocationDenied>()
                .expect("exhausted budget should deny");
            assert!(denied.to_string().contains("maximum of 1 use"), "{denied}");

            // Fresh permit for the same operation still blocks undeclared grandchildren.
            let op_with_undeclared = CompositeParentOp {
                write: false,
                label: "sneaky".to_owned(),
                call_undeclared_child: true,
                sleep_ms: 0,
            };
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                permit_for_op(
                    &op_with_undeclared,
                    OperationAuthorizationScope::Thread("thread-42".to_owned()),
                    Some(8.hours()),
                    None,
                    Some(1),
                )?,
            ))?;
            let blocked = op_with_undeclared.execute(&executor).await.unwrap_err();
            let denied = blocked
                .downcast_ref::<InvocationDenied>()
                .expect("undeclared child should be denied");
            assert!(
                denied.to_string().contains("Undeclared child call"),
                "{denied}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn expired_permit_and_post_upgrade_subspace_drift_fail_closed_with_diagnostics() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let op = CompositeParentOp {
                write: false,
                label: "drift".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };

            // 1. Expired permit (granted 2 hours ago with 1 hour timespan) fails closed.
            let expired_permit = OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: Uuid::new_v4(),
                operation: canonical_operation_name(CompositeParentOp::OPERATION_SHAPE),
                granted_at: Timestamp::now()
                    .checked_sub(Duration::from_secs(7_200))
                    .expect("valid past timestamp"),
                grant_timespan: Some(1.hour()),
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::Global,
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: operation_snapshot(&op)?,
                rule_id: None,
                note: None,
            };
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                expired_permit,
            ))?;

            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_authorization_policy(Arc::new(log.clone()));

            let expired_error = op.clone().execute(&executor).await.unwrap_err();
            let denied = expired_error
                .downcast_ref::<InvocationDenied>()
                .expect("expired permit should deny");
            assert!(denied.to_string().contains("expired"), "{denied}");

            // 2. Post-upgrade drift: stored snapshot lacks ChildReadOp, while actual operation now declares it.
            let outdated_snapshot = TransitiveActionSubspaceSnapshot {
                operation: canonical_operation_name(CompositeParentOp::OPERATION_SHAPE),
                subspace: "read-only".to_owned(),
                direct_effects: Vec::new(),
                children: Vec::new(),
            };
            let drifted_permit = OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: Uuid::new_v4(),
                operation: canonical_operation_name(CompositeParentOp::OPERATION_SHAPE),
                granted_at: Timestamp::now(),
                grant_timespan: Some(8.hours()),
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::Global,
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: outdated_snapshot,
                rule_id: None,
                note: None,
            };
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                drifted_permit,
            ))?;

            let drift_error = op.execute(&executor).await.unwrap_err();
            let denied = drift_error
                .downcast_ref::<InvocationDenied>()
                .expect("drifted permit should fail closed");
            assert!(
                denied
                    .to_string()
                    .contains("Operation definition changed since you permitted this"),
                "{denied}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn persisted_decision_log_reloads_global_permits_and_denies_hard_blocks_on_children()
-> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("decisions.ndjson");
            let op = CompositeParentOp {
                write: false,
                label: "reloaded".to_owned(),
                call_undeclared_child: false,
                sleep_ms: 0,
            };
            {
                let log = OperationAuthorizationDecisionLog::open(path.clone())?;
                log.record_decision(OperationAuthorizationDecisionResponse::permit(
                    permit_for_op(
                        &op,
                        OperationAuthorizationScope::Global,
                        Some(8.hours()),
                        None,
                        None,
                    )?,
                ))?;
                // Turn-scoped denial stays memory-only and will not block after reload.
                log.record_decision(OperationAuthorizationDecisionResponse::Deny(
                    OperationAuthorizationDenyDetails {
                        decided_at: Timestamp::now(),
                        operation: canonical_operation_name(GrandchildReadOp::OPERATION_SHAPE),
                        reason: "ephemeral turn deny".to_owned(),
                        scope: OperationAuthorizationScope::Turn("turn-1".to_owned()),
                        rule_id: None,
                        rule_definition: None,
                    },
                ))?;
            }

            let reloaded = OperationAuthorizationDecisionLog::open(path)?;
            let observed_calls = Arc::new(AtomicUsize::new(0));
            struct CountingAbstain(Arc<AtomicUsize>);
            impl OperationAuthorizationPolicy for CountingAbstain {
                fn preview<'a>(
                    &'a self,
                    _request: &'a OperationAuthorizationDecisionRequest,
                ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                    Box::pin(async { Ok(OperationAuthorizationDecision::Abstain) })
                }

                fn evaluate<'a>(
                    &'a self,
                    _request: &'a OperationAuthorizationDecisionRequest,
                ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                    self.0.fetch_add(1, Ordering::SeqCst);
                    Box::pin(async { Ok(OperationAuthorizationDecision::Abstain) })
                }
            }

            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_scope_context(
                OperationAuthorizationScopeContext::default().with_turn_id("turn-1"),
            )
            .with_authorization_policy(Arc::new(reloaded.clone()))
            .with_authorization_policy(Arc::new(CountingAbstain(Arc::clone(&observed_calls))));

            // Reloaded global permit authorizes Parent -> Child -> Grandchild (3 evaluations).
            assert_eq!(op.clone().execute(&executor).await?, "grandchild:reloaded");
            assert_eq!(observed_calls.load(Ordering::SeqCst), 3);

            // Adding a hard Deny on GrandchildReadOp blocks the nested child even under the active parent permit.
            reloaded.record_decision(OperationAuthorizationDecisionResponse::Deny(
                OperationAuthorizationDenyDetails {
                    decided_at: Timestamp::now(),
                    operation: canonical_operation_name(GrandchildReadOp::OPERATION_SHAPE),
                    reason: "grandchild explicitly forbidden".to_owned(),
                    scope: OperationAuthorizationScope::Global,
                    rule_id: Some("rule:block-grandchild".to_owned()),
                    rule_definition: None,
                },
            ))?;
            let blocked = op.execute(&executor).await.unwrap_err();
            let denied = blocked
                .downcast_ref::<InvocationDenied>()
                .expect("hard child deny must override parent permit");
            assert!(
                denied
                    .to_string()
                    .contains("grandchild explicitly forbidden"),
                "{denied}"
            );
            Ok(())
        })
        .await
}
