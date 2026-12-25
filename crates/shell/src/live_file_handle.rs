use crate::file_lease_view::FileLeaseView;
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
        let handle = Arc::new(Self {
            id,
            descriptor,
            inner: Arc::new(LiveFileHandleInner {
                file: std::sync::Mutex::new(Some(file)),
                ..Default::default()
            }),
        });
        FileLeaseView::publish(handle, executor)
    }
    pub(crate) fn access(
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
        right: Right,
        operation: impl FnOnce(&mut File, &LiveFileHandleInner, bool) -> Result<CliOutput>,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("Pipe an open file handle"))?;
        let file = FileLeaseView::resolve(&input, executor)?;
        let rights = &file.descriptor.rights;
        if executor.caller() != &file.descriptor.owner || !executor.caller().is_human() {
            let request = executor
                .admitted_stage()
                .ok_or_else(|| eyre!("Missing file authorization"))?;
            ensure!(
                request.effective_caller() == *executor.caller()
                    && request
                        .referenced_resources()
                        .any(|r| r.live_handle_id == Some(file.id)
                            && r.generation == file.descriptor.generation
                            && r.required_rights.contains(&right)),
                "File operation not admitted"
            );
        }
        ensure!(
            rights.contains(&right),
            "File lease requires {} access",
            match right {
                Right::Read => "read",
                Right::Write => "write",
                Right::CreateNew => "create-new",
                Right::Append => "append",
                Right::Seek => "seek",
                Right::Subscribe => "subscribe",
                Right::Control => "control",
                Right::Approve => "approve",
                Right::Revoke => "revoke",
                Right::Delegate => "delegate",
            }
        );
        let mut guard = file
            .inner
            .file
            .lock()
            .map_err(|error| eyre!("File lock unavailable: {error}"))?;
        let result = operation(
            guard.as_mut().ok_or_else(|| eyre!("Revoked file"))?,
            &file.inner,
            rights.contains(&Right::Append),
        )?;
        let mut p = input.provenance().clone();
        let mut descriptor = file.descriptor.clone();
        if descriptor.required_rights.is_empty() {
            descriptor.required_rights = vec![Right::Read];
        }
        if !p.resources.contains(&descriptor) {
            p.resources.push(descriptor);
        }
        Ok(result.with_provenance(p))
    }
}
