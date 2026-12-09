use crate::CacheInvalidatableRequest;
use crate::CloudTerrastodonExecutor;
use crate::ExecutableRequest;
use crate::ExecutionEvent;
use crate::ExecutionFuture;
use crate::InvocationDenied;
use crate::InvocationPlan;
use crate::ObservedRequestExecution;
use crate::Operation;
use crate::collect_argument_shapes;
use crate::start_canonicalizing_arguments;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use std::future::IntoFuture;
use std::time::Instant;
use tracing::Instrument;
use tracing::Span;
use tracing::debug;

/// A request bound to its caller's executor and tracing context, ready to await.
#[must_use = "A bound request does nothing until awaited"]
pub struct RequestExecution<'a, R: ExecutableRequest> {
    // Binding cannot be changed independently of the captured caller span.
    pub(crate) executor: &'a CloudTerrastodonExecutor,
    pub(crate) request: R,
    pub(crate) span: Span,
    #[allow(
        clippy::type_complexity,
        reason = "Retain optional invalidation's trait witness without requiring every executable request to support it"
    )]
    pub(crate) invalidation: Option<
        for<'b> fn(&'b R, &'b CloudTerrastodonExecutor) -> ExecutionFuture<'b, (), R::Error>,
    >,
}

impl<'a, R> RequestExecution<'a, R>
where
    R: CacheInvalidatableRequest + 'a,
    R::Output: 'a,
{
    /// Invalidate this request through the same cache owner used for execution.
    pub fn invalidate(&self) -> ExecutionFuture<'_, ()> {
        self.request.invalidate(self.executor)
    }

    /// Optionally invalidate the request's cache entries before executing it.
    ///
    /// Both steps happen only when awaited, within the binding's tracing context
    /// and one linked child scope. Failed invalidation prevents execution;
    /// `false` executes without invoking the invalidation contract.
    /// Invalidation failures convert into the request's error without erasing
    /// errors returned by the request itself.
    pub fn with_invalidation(mut self, invalidate_cache: bool) -> Self
    where
        R::Error: From<eyre::Report> + 'a,
    {
        self.invalidation = invalidate_cache.then_some(|request, executor| {
            let invalidation = request.invalidate(executor);
            Box::pin(async move { invalidation.await.map_err(R::Error::from) })
        });
        self
    }
}

impl<R: ExecutableRequest + HasCacheKey> HasCacheKey for RequestExecution<'_, R> {
    fn cache_key(&self) -> Result<CacheKey> {
        self.request.cache_key()
    }
}

impl<'a, R> RequestExecution<'a, R>
where
    R: ExecutableRequest + 'a,
    R::Output: 'a,
    R::Error: 'a,
{
    /// Observe this caller's lifecycle and initializer progress in the caller's
    /// task. The callback may borrow local state and need not be Send or Sync.
    /// Notifications must return promptly without synchronously waiting for
    /// execution or cache work. Dropping the bound future emits no terminal event.
    pub fn observe<F>(self, observer: F) -> ObservedRequestExecution<'a, R::Output, R::Error, F>
    where
        F: FnMut(ExecutionEvent),
    {
        let (sender, events) = tokio::sync::mpsc::unbounded_channel();
        let executor = self.executor.with_observer(sender);
        ObservedRequestExecution {
            work: self.run(executor, true, None),
            events,
            observer: Box::new(observer),
        }
    }

    fn run(
        self,
        executor: CloudTerrastodonExecutor,
        observe_admission: bool,
        approved_root: Option<String>,
    ) -> ExecutionFuture<'a, R::Output, R::Error> {
        let Self {
            request,
            span,
            invalidation,
            ..
        } = self;
        Box::pin(
            async move {
                let request_type = std::any::type_name::<R>();
                let base_type = request_type
                    .split_once('<')
                    .map_or(request_type, |(base, _)| base);
                let request_name = base_type
                    .rsplit_once("::")
                    .map_or(base_type, |(_, name)| name);
                let started = Instant::now();
                debug!(request = request_type, "Executing {request_name}");
                let result = executor
                    .cancellable_scope(move |child| async move {
                        request.validate_arguments()?;
                        let (child, execution_timeout) = if child.requires_invocation_admission() {
                            let mut operation = request.operation_name();
                            let plan = request.invocation_plan().or_else(|| {
                                RegisteredOperation::legacy_snapshot_for_name(&operation).map(
                                    |snapshot| {
                                        operation = snapshot.operation.clone();
                                        InvocationPlan::from_snapshot(snapshot)
                                    },
                                )
                            });
                            let argument_shapes = if child.has_authorization_policies() {
                                request.with_reflected_arguments(|arguments| {
                                    arguments
                                        .map(|peek| collect_argument_shapes(peek.shape()))
                                        .unwrap_or_default()
                                })
                            } else {
                                Vec::new()
                            };
                            let canonicalized = if child.has_authorization_policies() {
                                let canonicalization =
                                    request.with_reflected_arguments(|arguments| {
                                        arguments
                                            .map(|peek| start_canonicalizing_arguments(peek, &child))
                                    });
                                match canonicalization {
                                    Some(future) => Some(future.await.map_err(|error| {
                                        InvocationDenied::new(format!(
                                            "Failed to canonicalize arguments for `{operation}`: {error:#}"
                                        ))
                                    })?),
                                    None => None,
                                }
                            } else {
                                None
                            };
                            let (child, timeout) = child
                                .admit_invocation_with_metadata(
                                    operation.clone(),
                                    argument_shapes,
                                    plan,
                                    canonicalized,
                                    approved_root.as_deref(),
                                )
                                .await?;
                            (child, timeout.map(|duration| (duration, operation)))
                        } else {
                            (child, None)
                        };
                        let child = request.bind_authentication(child)?;
                        let run_body = move |child: CloudTerrastodonExecutor| async move {
                            child
                                .with_account_cancellation(move |child| async move {
                                    if observe_admission {
                                        child.report_event(ExecutionEvent::Admitted);
                                    }
                                    if let Some(invalidate) = invalidation {
                                        debug!(
                                            request = request_type,
                                            "Invalidating request cache before execution"
                                        );
                                        invalidate(&request, &child).await?;
                                        child.cancellation().bail_if_cancelled()?;
                                    }
                                    request.run(child).await
                                })
                                .await
                        };
                        match execution_timeout {
                            Some((timeout, operation)) => {
                                child
                                    .with_execution_timeout(timeout, operation, run_body)
                                    .await
                            }
                            None => run_body(child).await,
                        }
                    })
                    .await;
                debug!(
                    request = request_type,
                    elapsed_ms = started.elapsed().as_millis(),
                    success = result.is_ok(),
                    "Finished {request_name}"
                );
                result
            }
            .instrument(span),
        )
    }
}

impl<'a, R> RequestExecution<'a, R>
where
    R: Operation + 'a,
    R::Output: 'a,
    R::Error: 'a,
{
    /// Invoke the host's selected operation under its existing reviewed root plan.
    /// The host must already have reviewed this exact value when approval is required.
    #[doc(hidden)]
    pub fn invoke_approved_root(self) -> ExecutionFuture<'a, R::Output, R::Error> {
        let executor = self.executor.clone();
        self.run(
            executor,
            false,
            Some(canonical_operation_name(R::OPERATION_SHAPE)),
        )
    }
}

impl<'a, R> IntoFuture for RequestExecution<'a, R>
where
    R: ExecutableRequest + 'a,
    R::Output: 'a,
    R::Error: 'a,
{
    type Output = Result<R::Output, R::Error>;
    type IntoFuture = ExecutionFuture<'a, R::Output, R::Error>;

    fn into_future(self) -> Self::IntoFuture {
        let executor = self.executor.clone();
        self.run(executor, false, None)
    }
}
