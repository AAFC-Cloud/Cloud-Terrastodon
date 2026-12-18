use crate::shell_stream::ShellStream;
use std::sync::Arc;
pub(crate) struct ShellStreamHandle(pub Arc<ShellStream>);

use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleId;
use cloud_terrastodon_execution::ResourceDescriptor;

impl ShellStreamHandle {
    pub(crate) fn into_output(self) -> CliOutput {
        let lease = self.0.clone();
        CliOutput::from_live_handle(self, lease)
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
