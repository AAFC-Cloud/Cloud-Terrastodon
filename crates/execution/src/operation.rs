use crate::CloudTerrastodonExecutor;
use crate::ExecutionFuture;
use crate::InvocationDenied;
use crate::InvocationDescription;
use crate::OperationAuthentication;
use cloud_terrastodon_registry::InvocationConstraints;
use facet::Facet;
use teamy_cancellation::CancellationError;

/// An executable operation with typed arguments, results, and dependencies.
/// SDK requests can own their arguments and CLI operations can borrow them.
pub trait Operation: Sized + Send {
    /// The argument type as borrowed for the duration of inspection.
    type Arguments<'a>: Facet<'a> + ?Sized;
    /// The inputs used to describe a call, which a parent can supply before
    /// it has enough information to construct the executable child.
    type DescribableArguments<'a>;
    type Output: Send;
    type Error: Send + From<CancellationError> + From<InvocationDenied> + From<eyre::Report>;

    /// Borrow the arguments used by this invocation.
    fn arguments(&self) -> &Self::Arguments<'_>;

    /// Supply the description inputs for this concrete invocation.
    fn describable_arguments<'a>(
        arguments: &'a Self::Arguments<'a>,
    ) -> Self::DescribableArguments<'a>;

    /// Describe the call and its immediate dependencies. Without arguments,
    /// include every possible effect and dependency for catalogue discovery.
    fn describe(arguments: Option<Self::DescribableArguments<'_>>) -> InvocationDescription;

    /// Check argument invariants before resolving or admitting authentication.
    fn validate(_arguments: &Self::Arguments<'_>) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Resolve reviewable selections in arguments before approval.
    fn bind<'a>(
        _arguments: &'a mut Self::Arguments<'_>,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>, Self::Error> {
        Box::pin(async { Ok(None) })
    }

    /// Supply the concrete credential selection and target for runtime admission.
    fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error> {
        Ok(None)
    }

    fn invoke<'a>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a;
}
