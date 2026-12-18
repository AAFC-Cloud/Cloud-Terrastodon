use crate::LiveHandle;
use crate::LiveHandleId;
use crate::LiveHandleRegistry;
use crate::ResourceDescriptor;
use std::sync::Arc;

/// Retains a lease for a pipeline without exposing the resource's control API.
/// Only a producer already holding the concrete handle can test identity.
#[derive(Clone)]
pub struct LiveHandleRef(Arc<dyn LiveHandle>);

impl LiveHandleRef {
    pub fn new(handle: Arc<dyn LiveHandle>) -> Self {
        Self(handle)
    }
    pub fn handle_id(&self) -> LiveHandleId {
        self.0.handle_id()
    }
    pub fn descriptor(&self) -> ResourceDescriptor {
        self.0.descriptor()
    }
    pub fn receipt_summary(&self) -> String {
        self.0.receipt_summary()
    }
    pub fn register(&self, registry: &LiveHandleRegistry) -> ResourceDescriptor {
        registry.register(&self.0)
    }
    pub fn matches(&self, handle: &Arc<dyn LiveHandle>) -> bool {
        Arc::ptr_eq(&self.0, handle)
    }
}
