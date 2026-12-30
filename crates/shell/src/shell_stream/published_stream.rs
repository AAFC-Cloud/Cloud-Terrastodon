use super::ShellStream;
use crate::ShellPipelineShape;
use crate::shell_stream_handle::ShellStreamHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::StreamCursor;
use eyre::Result;
use eyre::ensure;
use facet_value::Value;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The host's view of a newly published result. Only the producer hands this to
/// its display callback. A workspace binding retains a handle for permission
/// checks and cannot be converted back into the host's view.
pub struct PublishedStream(pub(super) Arc<ShellStream>);

impl PublishedStream {
    pub fn item_count(&self) -> usize {
        self.0.history.len()
    }

    /// Return the static pipeline shape captured when this stream started, if known.
    #[must_use]
    pub fn shape(&self) -> Option<ShellPipelineShape> {
        self.0.shape.clone()
    }

    pub fn handle(&self) -> CliOutput {
        ShellStreamHandle(self.0.clone()).into_output()
    }

    pub fn snapshot(&self) -> Result<CliOutput> {
        ensure!(!self.0.revoked.load(Ordering::Acquire), "Stream revoked");
        Ok(self.0.snapshot())
    }

    pub fn subscribe(&self) -> Result<StreamCursor<Value>> {
        ensure!(!self.0.revoked.load(Ordering::Acquire), "Stream revoked");
        Ok(self.0.history.subscribe())
    }

    pub fn can_force_terminate(&self) -> bool {
        self.0.provider.available()
    }
    pub fn force_terminate(&self) -> bool {
        self.0.provider.terminate()
    }

    pub fn provider_state(&self) -> Option<CliOutput> {
        let (value, lineage) = self.0.provider.state.lock().ok()?.clone()?;
        Some(CliOutput::facet(value).with_provenance(lineage.join(&self.0.provenance())))
    }
}
