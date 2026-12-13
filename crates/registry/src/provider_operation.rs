use crate::ActionSubspace;
use crate::ActionSubspaceSpec;
use crate::ExecutionFuture;
use crate::InvocationDenied;
use crate::RegisteredOperation;
use crate::RegisteredThing;
use crate::TransitiveActionSubspaceSnapshot;
use crate::action_subspace_variant;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationScope;

/// A typed operation hosted by a companion. Its application supplies the
/// admitted service binding. Only reflected arguments, output and action
/// space enter discovery. The binding never crosses the process boundary.
///
/// The same implementation supplies standalone CLI results and provider
/// results. Register with `register_operation!(Args, provider)` after
/// registering the arguments as a Thing.
pub trait ProviderOperation: Facet<'static> + RegisteredThing + Send + Sized + 'static {
    /// Provider-owned state needed for this operation, e.g. its model store.
    type Service: Sync + ?Sized;
    type Output: Facet<'static> + Send + 'static;
    type Error: Send + From<CancellationError> + From<InvocationDenied> + From<eyre::Report>;
    type Subspace: ActionSubspace;

    fn subspace(&self) -> Self::Subspace;
    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec;

    /// Resolve the exact effects for the parsed arguments before admission.
    fn proposed_action(&self) -> eyre::Result<TransitiveActionSubspaceSnapshot> {
        let (_, index) = action_subspace_variant(self.subspace())?;
        let action = RegisteredOperation::expand_snapshot_for_shape(Self::SHAPE, index)?;
        ensure!(
            action.has_effects(),
            "provider operation declares no effects"
        );
        Ok(action)
    }

    /// Execute with the provider's service and the caller's bounded scope.
    fn invoke<'a>(
        self,
        service: &'a Self::Service,
        scope: &'a CancellationScope,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>;
}
