#![cfg(test)]

use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CacheInvalidatableRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationDenied;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::Effect;
use eyre::Result;
use jiff::Timestamp;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationToken;

// Deliberately neither Sync nor convertible into an eyre report. A direct
// invocation can retain borrowed recovery data without a registry contract.
#[derive(Debug)]
enum RequestFailure<'a> {
    Partial(Cell<&'a str>),
    Cancelled(CancellationError),
    Invalidation(eyre::Report),
    Denied(InvocationDenied),
}

impl From<CancellationError> for RequestFailure<'_> {
    fn from(error: CancellationError) -> Self {
        Self::Cancelled(error)
    }
}

impl From<eyre::Report> for RequestFailure<'_> {
    fn from(error: eyre::Report) -> Self {
        Self::Invalidation(error)
    }
}

impl From<InvocationDenied> for RequestFailure<'_> {
    fn from(error: InvocationDenied) -> Self {
        Self::Denied(error)
    }
}

struct ProbeRequest<'a> {
    write: bool,
    target: Option<AzureDevOpsProjectArgument<'static>>,
    admissions: &'a AtomicUsize,
}

impl ExecutableRequest for ProbeRequest<'_> {
    type Output = ();
    type Error = eyre::Report;

    fn with_reflected_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Option<Peek<'_, '_>>) -> R,
    {
        inspect(self.target.as_ref().map(Peek::new))
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        let effects: &[Effect] = if self.write {
            &[Effect::Write]
        } else {
            &[Effect::Read]
        };
        Some(InvocationPlan::for_operation::<Self>(effects, Vec::new()))
    }

    fn bind_authentication(
        &self,
        executor: CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        self.admissions.fetch_add(1, Ordering::SeqCst);
        Ok(executor)
    }

    fn run<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, ()>
    where
        Self: 'a,
    {
        Box::pin(async { Ok(()) })
    }
}

impl CacheInvalidatableRequest for ProbeRequest<'_> {
    fn invalidate<'a>(
        &'a self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, ()> {
        Box::pin(async move {
            self.admissions.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
}

#[tokio::test]
async fn approved_invocation_rejects_undeclared_children_and_concrete_writes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            struct Command;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_approved_invocation(InvocationPlan::for_operation::<Command>(
                &[],
                vec![InvocationPlan::for_operation::<ProbeRequest<'_>>(
                    &[Effect::Read],
                    Vec::new(),
                )],
            ))?;
            let admissions = AtomicUsize::new(0);
            let write = ProbeRequest {
                write: true,
                target: None,
                admissions: &admissions,
            };
            let error = write.execute(&executor).await.unwrap_err();
            let denied = error
                .downcast_ref::<InvocationDenied>()
                .unwrap()
                .to_string();
            assert!(denied.contains("Unapproved Write") && denied.contains("Command →"));
            assert_eq!(admissions.load(Ordering::SeqCst), 0);

            let undeclared = FailingRequest {
                choice: "unused",
                runs: &admissions,
                invalidations: &admissions,
                reject_invalidation: false,
            };
            let error = undeclared
                .execute(&executor)
                .with_invalidation(true)
                .await
                .unwrap_err();
            let RequestFailure::Denied(denied) = error else {
                panic!("expected an invocation denial, got {error:?}");
            };
            assert!(denied.to_string().contains("Undeclared child call"));
            assert_eq!(admissions.load(Ordering::SeqCst), 0);

            for _ in 0..2 {
                ProbeRequest {
                    write: false,
                    target: None,
                    admissions: &admissions,
                }
                .execute(&executor)
                .await?;
            }
            assert_eq!(admissions.load(Ordering::SeqCst), 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn invocation_policy_rejects_unapproved_reflected_target_before_authentication_or_invalidation()
-> Result<()> {
    struct AllowedProjects(Vec<AzureDevOpsProjectArgument<'static>>);

    impl OperationAuthorizationPolicy for AllowedProjects {
        fn evaluate<'a>(
            &'a self,
            request: &'a OperationAuthorizationDecisionRequest,
        ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
            self.preview(request)
        }

        fn preview<'a>(
            &'a self,
            request: &'a OperationAuthorizationDecisionRequest,
        ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
            Box::pin(async move {
                let target = request
                    .canonical_arguments
                    .as_ref()
                    .and_then(|args| args.as_value().as_string())
                    .map(|value| value.as_str());
                if target.is_some_and(|project| {
                    self.0.iter().any(|allowed| allowed.to_string() == project)
                }) {
                    return Ok(OperationAuthorizationDecision::Abstain);
                }
                Ok(OperationAuthorizationDecision::Deny(
                    OperationAuthorizationDenyDetails {
                        decided_at: Timestamp::now(),
                        operation: request.operation.clone(),
                        reason: "Unapproved Azure DevOps project".to_owned(),
                        scope: OperationAuthorizationScope::Global,
                        rule_id: Some("test:allowed-projects".to_owned()),
                        rule_definition: None,
                    },
                ))
            })
        }
    }

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let allowed = ["Approved", "Alternative"]
                .into_iter()
                .map(|project| project.parse::<AzureDevOpsProjectArgument<'static>>())
                .collect::<Result<Vec<_>>>()?;
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_authorization_policy(Arc::new(AllowedProjects(allowed)));
            let calls = AtomicUsize::new(0);
            for target in [None, Some("Unapproved".parse()?)] {
                let error = ProbeRequest {
                    write: false,
                    target,
                    admissions: &calls,
                }
                .execute(&executor)
                .with_invalidation(true)
                .await
                .unwrap_err();
                assert!(
                    error
                        .downcast_ref::<InvocationDenied>()
                        .unwrap()
                        .to_string()
                        .contains("Unapproved Azure DevOps project")
                );
                assert_eq!(calls.load(Ordering::SeqCst), 0);
            }
            ProbeRequest {
                write: false,
                target: Some("Alternative".parse()?),
                admissions: &calls,
            }
            .execute(&executor)
            .with_invalidation(true)
            .await?;
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            Ok(())
        })
        .await
}

struct FailingRequest<'a> {
    choice: &'a str,
    runs: &'a AtomicUsize,
    invalidations: &'a AtomicUsize,
    reject_invalidation: bool,
}

impl<'input> ExecutableRequest for FailingRequest<'input> {
    type Output = ();
    type Error = RequestFailure<'input>;

    fn run<'a>(
        self,
        _executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a,
    {
        Box::pin(async move {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Err(RequestFailure::Partial(Cell::new(self.choice)))
        })
    }
}

impl CacheInvalidatableRequest for FailingRequest<'_> {
    fn invalidate<'a>(
        &'a self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, ()> {
        Box::pin(async move {
            self.invalidations.fetch_add(1, Ordering::SeqCst);
            if self.reject_invalidation {
                return Err(std::io::Error::other("synthetic invalidation failure").into());
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn both_execution_spellings_preserve_borrowed_non_sync_recovery_data() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let choice = String::from("selected item");
            let runs = AtomicUsize::new(0);
            let invalidations = AtomicUsize::new(0);
            let request = || FailingRequest {
                choice: &choice,
                runs: &runs,
                invalidations: &invalidations,
                reject_invalidation: false,
            };
            let failures = [
                executor.execute(request()).await.unwrap_err(),
                request().execute(&executor).await.unwrap_err(),
            ];
            for failure in failures {
                let RequestFailure::Partial(selected) = failure else {
                    panic!("the request's recovery data was lost: {failure:?}");
                };
                assert!(std::ptr::eq(selected.get().as_ptr(), choice.as_ptr()));
                selected.set("recovered item");
                assert_eq!(selected.get(), "recovered item");
            }
            assert_eq!(runs.load(Ordering::SeqCst), 2);
            assert_eq!(invalidations.load(Ordering::SeqCst), 0);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn invalidation_preserves_request_errors_and_converts_its_own_failure() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(|scope| async move {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let choice = String::from("selected item");
            let runs = AtomicUsize::new(0);
            let invalidations = AtomicUsize::new(0);
            let request = |reject_invalidation| FailingRequest {
                choice: &choice,
                runs: &runs,
                invalidations: &invalidations,
                reject_invalidation,
            };
            for invalidate in [false, true] {
                let failure = request(false)
                    .execute(&executor)
                    .with_invalidation(invalidate)
                    .await
                    .unwrap_err();
                let RequestFailure::Partial(selected) = failure else {
                    panic!("invalidation erased the request error: {failure:?}");
                };
                assert!(std::ptr::eq(selected.get().as_ptr(), choice.as_ptr()));
                assert_eq!(
                    invalidations.load(Ordering::SeqCst),
                    usize::from(invalidate)
                );
            }
            let failure = executor
                .execute(request(true))
                .with_invalidation(true)
                .await
                .unwrap_err();
            let RequestFailure::Invalidation(error) = failure else {
                panic!("invalidation failure used the wrong error path: {failure:?}");
            };
            assert_eq!(
                error.downcast_ref::<std::io::Error>().unwrap().to_string(),
                "synthetic invalidation failure"
            );
            assert_eq!(invalidations.load(Ordering::SeqCst), 2);
            assert_eq!(runs.load(Ordering::SeqCst), 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn cancelled_execution_returns_a_typed_cause_without_starting_the_request() -> Result<()> {
    let token = CancellationToken::new();
    token
        .with_async_scope(|scope| async {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let runs = AtomicUsize::new(0);
            let invalidations = AtomicUsize::new(0);
            token.request_cancel("synthetic caller cancellation");
            let failure = executor
                .execute(FailingRequest {
                    choice: "selected item",
                    runs: &runs,
                    invalidations: &invalidations,
                    reject_invalidation: false,
                })
                .await
                .unwrap_err();
            let RequestFailure::Cancelled(error) = failure else {
                panic!("execution lost the typed cancellation cause: {failure:?}");
            };
            assert!(error.to_string().contains("synthetic caller cancellation"));
            assert_eq!(runs.load(Ordering::SeqCst), 0);
            assert_eq!(invalidations.load(Ordering::SeqCst), 0);
            Ok(())
        })
        .await
}
