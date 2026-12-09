use crate::CloudTerrastodonExecutor;
use crate::ExecutionFuture;
use crate::InvocationDenied;
use crate::OperationAuthentication;
use cloud_terrastodon_registry::ActionSpace;
use cloud_terrastodon_registry::ActionSubspace;
use cloud_terrastodon_registry::ActionSubspaceRef;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::RegisteredOperation;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::action_subspace_variant;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use teamy_cancellation::CancellationError;

/// An executable operation implemented directly on its typed Facet arguments.
pub trait Operation: Sized + Send {
    /// Unit-variant Facet enum partitioning this operation's execution modes.
    type Subspace: ActionSubspace;
    type Output: Send;
    type Error: Send + From<CancellationError> + From<InvocationDenied> + From<eyre::Report>;

    /// Static Facet shape of this operation's arguments (`<Self as Facet>::SHAPE`).
    const OPERATION_SHAPE: &'static Shape;

    /// Inspect this operation's concrete arguments via Facet reflection.
    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R;

    /// Identify the concrete action subspace selected by these arguments.
    fn subspace(&self) -> Self::Subspace;

    /// Declare this subspace's 1-layer-deep direct effects and possible child subspaces.
    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec;

    /// Check argument invariants before resolving or admitting authentication.
    fn validate(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Supply the concrete credential selection and target for runtime admission.
    fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error> {
        Ok(None)
    }

    /// Execute this operation with its bound child executor.
    fn invoke<'a>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Self::Output, Self::Error>
    where
        Self: 'a,
        Self::Output: 'a,
        Self::Error: 'a;
}

/// Build a compile-time-checked reference to one subspace of a child [`Operation`].
pub fn action_subspace_ref<T: Operation>(subspace: T::Subspace) -> ActionSubspaceRef {
    ActionSubspaceRef::of_shape(T::OPERATION_SHAPE, subspace)
}

/// Build a compile-time-checked reference to a legacy `register_executable_request!`
/// child whose synthetic action space is [`SingleActionSubspace::Default`].
pub fn legacy_request_subspace_ref<T: Facet<'static>>() -> ActionSubspaceRef {
    ActionSubspaceRef::of_shape(T::SHAPE, SingleActionSubspace::Default)
}

/// Expand the concrete action subspace of `operation` into a transitive snapshot tree.
pub fn operation_snapshot<T: Operation>(
    operation: &T,
) -> Result<TransitiveActionSubspaceSnapshot> {
    let (_, subspace_index) = action_subspace_variant(operation.subspace())?;
    if RegisteredOperation::for_shape(T::OPERATION_SHAPE)?.is_some() {
        return RegisteredOperation::expand_snapshot_for_shape(T::OPERATION_SHAPE, subspace_index);
    }
    let space = ActionSpace::build::<T::Subspace>(T::OPERATION_SHAPE, T::subspace_spec)?;
    space.expand_snapshot(subspace_index, &RegisteredOperation::action_space_for_shape)
}
