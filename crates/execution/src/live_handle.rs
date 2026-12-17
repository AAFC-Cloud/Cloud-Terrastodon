use crate::LiveHandleId;
use crate::ResourceDescriptor;
/// The last owning reference releases the underlying resource.
pub trait LiveHandle: std::any::Any + Send + Sync + 'static {
    fn handle_id(&self) -> LiveHandleId;
    fn descriptor(&self) -> ResourceDescriptor;
    fn revoke(&self);
    fn receipt_summary(&self) -> String;
}
