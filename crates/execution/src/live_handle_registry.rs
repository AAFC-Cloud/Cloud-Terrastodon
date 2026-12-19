use crate::LiveHandle;
use crate::LiveHandleId;
use crate::LiveHandleRef;
use crate::ResourceDescriptor;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::Weak;
type Entry = (Weak<dyn LiveHandle>, ResourceDescriptor);
/// Weak leases. Retain live tombstones so re-registration cannot revive old grants.
#[derive(Default)]
pub struct LiveHandleRegistry {
    entries: Mutex<BTreeMap<LiveHandleId, Entry>>,
}
impl LiveHandleRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(&self, handle: &Arc<dyn LiveHandle>) -> ResourceDescriptor {
        let id = handle.handle_id();
        let mut descriptor = handle.descriptor();
        descriptor.live_handle_id = Some(id);
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|_, (weak, _)| weak.strong_count() != 0);
        let (weak, stored) = entries
            .entry(id)
            .or_insert_with(|| (Arc::downgrade(handle), descriptor.clone()));
        if weak.ptr_eq(&Arc::downgrade(handle))
            && !stored.revoked
            && stored.generation == descriptor.generation
            && stored.owner == descriptor.owner
            && stored.id == descriptor.id
            && stored.kind == descriptor.kind
            && descriptor.rights.iter().all(|r| stored.rights.contains(r))
        {
            descriptor
        } else {
            descriptor.revoked = true;
            descriptor
        }
    }
    fn entry(&self, id: LiveHandleId) -> Option<Entry> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
    }
    pub fn lookup(&self, id: LiveHandleId) -> Option<ResourceDescriptor> {
        let (weak, d) = self.entry(id)?;
        let mut current = weak.upgrade()?.descriptor();
        current.live_handle_id = Some(id);
        current.revoked |= d.revoked
            || current.owner != d.owner
            || current.kind != d.kind
            || current.id != d.id
            || current.generation != d.generation
            || !current.rights.iter().all(|r| d.rights.contains(r));
        current.generation = current.generation.max(d.generation);
        Some(current)
    }
    /// A live producer may narrow its registered rights, but cannot change identity.
    pub fn verify_lease(&self, resource: &ResourceDescriptor) -> bool {
        !resource.revoked
            && resource
                .live_handle_id
                .and_then(|id| self.lookup(id))
                .is_some_and(|current| {
                    !current.revoked
                        && current.generation == resource.generation
                        && current.owner == resource.owner
                        && current.kind == resource.kind
                        && current.id == resource.id
                        && resource
                            .required_rights
                            .iter()
                            .all(|r| current.rights.contains(r))
                })
    }
    pub fn resolve_live(&self, id: LiveHandleId) -> Option<LiveHandleRef> {
        let (weak, d) = self.entry(id)?;
        if !self.verify_lease(&d) {
            return None;
        }
        weak.upgrade()
            .filter(|h| !h.descriptor().revoked && h.descriptor().generation == d.generation)
            .map(LiveHandleRef::new)
    }
    /// The producer can tear down its own lease. A descriptor alone conveys no control.
    pub fn revoke_producer(&self, producer: &Arc<dyn LiveHandle>) -> bool {
        let id = producer.handle_id();
        self.resolve_live(id).is_some_and(|h| h.matches(producer)) && self.revoke(id)
    }
    pub(crate) fn revoke(&self, id: LiveHandleId) -> bool {
        let handle = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let Some((weak, d)) = entries.get_mut(&id) else {
                return false;
            };
            if d.revoked {
                return false;
            }
            d.revoked = true;
            d.generation = d.generation.saturating_add(1);
            weak.upgrade()
        };
        if let Some(handle) = handle {
            handle.revoke();
        }
        true
    }
    pub fn is_valid_lease(&self, id: LiveHandleId, expected_generation: u64) -> bool {
        self.lookup(id)
            .is_some_and(|d| !d.revoked && d.generation == expected_generation)
    }
}
