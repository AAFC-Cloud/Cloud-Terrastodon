use crate::live_file_handle_inner::LiveFileHandleInner;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleId;
use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use cloud_terrastodon_execution::ResourceDescriptor;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::any::Any;
use std::fs::File;
use std::sync::Arc;
/// An owning file capability. Neither a serialized descriptor nor an ID is a lease.
pub struct LiveFileHandle {
    id: LiveHandleId,
    descriptor: ResourceDescriptor,
    inner: Arc<LiveFileHandleInner>,
}
impl LiveHandle for LiveFileHandle {
    fn handle_id(&self) -> LiveHandleId {
        self.id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        let mut d = self.descriptor.clone();
        d.revoked = self.inner.file.lock().map_or(true, |f| f.is_none());
        d
    }
    fn revoke(&self) {
        self.inner
            .file
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }
    fn receipt_summary(&self) -> String {
        self.descriptor.id.clone()
    }
}
impl LiveFileHandle {
    pub(crate) fn lease(
        file: File,
        mut descriptor: ResourceDescriptor,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let id = LiveHandleId::new();
        descriptor.owner = executor.caller().clone();
        descriptor.live_handle_id = Some(id);
        descriptor.rights = std::mem::take(&mut descriptor.required_rights);
        let handle: Arc<dyn LiveHandle> = Arc::new(Self {
            id,
            descriptor,
            inner: Arc::new(LiveFileHandleInner {
                file: std::sync::Mutex::new(Some(file)),
                ..Default::default()
            }),
        });
        let d = executor.live_handles().register(&handle);
        ensure!(!d.revoked, "Lease registration failed");
        Ok(CliOutput::facet_live_handle(d, handle))
    }
    pub(crate) fn access(
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
        right: Right,
        operation: impl FnOnce(&mut File, &LiveFileHandleInner, bool) -> Result<CliOutput>,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("Pipe an open file handle"))?;
        let handle = input
            .live_handle()
            .ok_or_else(|| eyre!("Expected a live file handle"))?;
        let registered = executor
            .live_handles()
            .resolve_live(handle.handle_id())
            .ok_or_else(|| eyre!("Revoked or expired lease"))?;
        ensure!(Arc::ptr_eq(handle, &registered), "Mismatched lease");
        let file = (handle.as_ref() as &dyn Any)
            .downcast_ref::<Self>()
            .ok_or_else(|| eyre!("Expected a live file"))?;
        let rights = &file.descriptor.rights;
        ensure!(rights.contains(&right), "File lease requires {right:?}");
        let mut guard = file
            .inner
            .file
            .lock()
            .map_err(|_| eyre!("File lock poisoned"))?;
        let result = operation(
            guard.as_mut().ok_or_else(|| eyre!("Revoked file"))?,
            &file.inner,
            rights.contains(&Right::Append),
        )?;
        Ok(result.with_provenance(input.provenance().clone()))
    }
}
