use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
pub(crate) struct ProviderLease<'a>(pub &'a AtomicUsize);
impl Drop for ProviderLease<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
