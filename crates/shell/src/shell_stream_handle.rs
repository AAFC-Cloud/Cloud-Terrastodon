use crate::shell_stream::ShellStream;
use std::sync::Arc;
pub(crate) struct ShellStreamHandle(pub Arc<ShellStream>);

use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::{
    LiveHandle, LiveHandleId, ResourceCapabilityRight, ResourceDescriptor, ResourceKind,
};
use std::sync::atomic::Ordering;

impl ShellStreamHandle {
    pub(crate) fn into_output(self) -> CliOutput {
        let lease = self.0.clone();
        CliOutput::from_live_handle(self, lease)
    }
}

// Row views and the original output must register the same Arc allocation.
impl LiveHandle for ShellStream {
    fn handle_id(&self) -> LiveHandleId {
        self.handle_id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        use ResourceCapabilityRight::{Control, Read, Subscribe};
        let revoked = self.revoked.load(Ordering::Acquire);
        ResourceDescriptor {
            kind: ResourceKind::LiveStreamHandle,
            id: self.history.id().to_string(),
            owner: self.owner.clone(),
            live_handle_id: Some(self.handle_id),
            generation: u64::from(revoked),
            rights: vec![Read, Subscribe, Control],
            required_rights: vec![],
            revoked,
            label: Some(self.command.clone()),
        }
    }
    fn revoke(&self) {
        if !self.revoked.swap(true, Ordering::AcqRel) {
            self.history.cancel();
            self.provider.terminate();
        }
    }
    fn receipt_summary(&self) -> String {
        format!("Stream {}", self.history.id())
    }
}
impl LiveHandle for ShellStreamHandle {
    fn handle_id(&self) -> LiveHandleId {
        self.0.handle_id()
    }
    fn descriptor(&self) -> ResourceDescriptor {
        self.0.descriptor()
    }
    fn revoke(&self) {
        self.0.revoke()
    }
    fn receipt_summary(&self) -> String {
        self.0.receipt_summary()
    }
}
