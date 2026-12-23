use crate::LiveHandle;
use crate::LiveHandleId;
use crate::ResourceCapabilityRight;
use crate::ResourceDescriptor;
use eyre::Result;
use eyre::ensure;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// A separately revocable view that keeps its parent lease alive.
pub struct AttenuatedLiveHandle {
    parent: Arc<dyn LiveHandle>,
    handle_id: LiveHandleId,
    rights: Vec<ResourceCapabilityRight>,
    revoked: AtomicBool,
    generation: AtomicU64,
}
impl AttenuatedLiveHandle {
    pub fn try_attenuate(
        parent: Arc<dyn LiveHandle>,
        rights: Vec<ResourceCapabilityRight>,
    ) -> Result<Arc<Self>> {
        let descriptor = parent.descriptor();
        ensure!(!descriptor.revoked, "cannot attenuate a revoked handle");
        ensure!(
            rights.iter().all(|r| descriptor.rights.contains(r)),
            "cannot widen live handle rights"
        );
        Ok(Arc::new(Self {
            parent,
            handle_id: LiveHandleId::new(),
            rights,
            revoked: AtomicBool::new(false),
            generation: AtomicU64::new(descriptor.generation),
        }))
    }
}
impl LiveHandle for AttenuatedLiveHandle {
    fn handle_id(&self) -> LiveHandleId {
        self.handle_id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        let mut d = self.parent.descriptor();
        d.live_handle_id = Some(self.handle_id);
        d.revoked |= self.revoked.load(Ordering::Acquire);
        d.generation = d.generation.max(self.generation.load(Ordering::Acquire));
        d.rights.retain(|right| self.rights.contains(right));
        d
    }
    fn revoke(&self) {
        // A child cannot revoke its parent's broader authority.
        if !self.revoked.swap(true, Ordering::AcqRel) {
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
    }
    fn receipt_summary(&self) -> String {
        self.parent.receipt_summary()
    }
}
