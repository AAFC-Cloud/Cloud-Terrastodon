use crate::CloudTerrastodonExecutor;
use crate::ExecutionFuture;
use crate::InvocationDenied;
use crate::InvocationPlan;
use crate::Operation;
use crate::RequestExecution;
use crate::operation_snapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use facet_reflect::Peek;
use teamy_cancellation::CancellationError;

/// Operation data bound to explicit resources only when execution is awaited.
///
/// Put serializable selections on the request, and keep cancellation, providers,
/// cache handles, and caller callbacks in the bound execution. Only memoized
/// results need `Sync + 'static`; an ordinary result may borrow request data.
pub trait ExecutableRequest: Sized + Send {
    type Output: Send;
    /// Preserve operation-specific failures, including any recoverable result data.
    /// The execution boundary converts scope cancellation and invocation denials into this type.
    type Error: Send + From<CancellationError> + From<InvocationDenied>;

    /// Canonical operation identifier used for approval and child admission.
    fn operation_name(&self) -> String {
        std::any::type_name::<Self>().to_owned()
    }

    fn validate_arguments(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Inspect this invocation's typed arguments through Facet reflection when available.
    fn with_reflected_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Option<Peek<'_, '_>>) -> R,
    {
        inspect(None)
    }

    /// Describe this call's effects and possible immediate children from its
    /// concrete arguments. Scoped approval requires a declaration.
    fn invocation_plan(&self) -> Option<InvocationPlan> {
        None
    }

    /// Admit this request's authentication selection and retain its credential
    /// session through response handling and affected-cache invalidation.
    ///
    /// This runs on the request's child executor before invalidation or `run`.
    /// It does not change the caller's executor or choose a current account:
    /// the serializable request supplies the selection. The returned executor
    /// holds a lease so retirement can reject new work while already admitted
    /// required-completion work finishes. Token acquisition happens later at
    /// the transport boundary. Composite operations may additionally acquire
    /// leases for their child requests; unauthenticated operations use this
    /// default implementation.
    fn bind_authentication(
        &self,
        executor: CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor, Self::Error> {
        Ok(executor)
    }

    /// Execute with the correctly bound child scope and shared runtime resources.
    fn run<'a>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a;

    /// Equivalent to `executor.execute(self)`, including cancellation ownership.
    #[track_caller]
    fn execute<'a>(self, executor: &'a CloudTerrastodonExecutor) -> RequestExecution<'a, Self>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a,
    {
        executor.execute(self)
    }
}

impl<T: Operation> ExecutableRequest for T {
    type Output = T::Output;
    type Error = T::Error;

    fn operation_name(&self) -> String {
        canonical_operation_name(T::OPERATION_SHAPE)
    }

    fn validate_arguments(&self) -> Result<(), Self::Error> {
        self.validate()
    }

    fn with_reflected_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Option<Peek<'_, '_>>) -> R,
    {
        self.inspect_arguments(|arguments| inspect(Some(arguments)))
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        operation_snapshot(self)
            .inspect_err(|error| tracing::warn!(%error, "Unable to construct invocation plan"))
            .ok()
            .map(InvocationPlan::from_snapshot)
    }

    fn bind_authentication(
        &self,
        executor: CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor, Self::Error> {
        let Some(authentication) = self.authentication()? else {
            return Ok(executor);
        };
        Ok(executor.admit_operation_authentication(authentication)?)
    }

    fn run<'a>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a,
    {
        self.invoke(executor)
    }
}
