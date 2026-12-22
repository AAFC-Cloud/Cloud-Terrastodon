use crate::SharedFacetValue;
use facet_reflect::Peek;
use std::any::Any;

pub type SyncValueFn = fn(Box<dyn Any + Send>) -> eyre::Result<Box<dyn Any + Send>>;
pub type SyncRefFn = fn(&(dyn Any + Send)) -> eyre::Result<Box<dyn Any + Send>>;
pub type ReflectedRefFn = fn(Peek<'_, 'static>) -> eyre::Result<Box<dyn SharedFacetValue>>;
pub type SyncMutFn = fn(&mut (dyn Any + Send)) -> eyre::Result<Box<dyn Any + Send>>;

/// Synchronous invocation contracts that receive no execution capabilities.
#[derive(Clone, Copy)]
pub enum PureFunctionExecutor {
    SyncValue(SyncValueFn),
    /// Both entry points borrow the same concrete input. Facet projections
    /// may borrow a field, so there need not be an owned Any box to downcast.
    SyncRef {
        invoke: SyncRefFn,
        reflected: ReflectedRefFn,
    },
    SyncMut(SyncMutFn),
}
