use crate::LiveFileHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::ResourceDescriptor;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// Only the file owner can pair a concrete file with its registered lease.
/// Projecting the displayed descriptor never copies this private renderer.
pub(crate) struct FileLeaseView {
    file: Arc<LiveFileHandle>,
    descriptor: ResourceDescriptor,
}

impl FileLeaseView {
    pub(crate) fn publish(
        file: Arc<LiveFileHandle>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let handle: Arc<dyn LiveHandle> = file.clone();
        let descriptor = executor.live_handles().register(&handle);
        ensure!(!descriptor.revoked, "Lease registration failed");
        Ok(CliOutput::from_live_handle(
            Self { file, descriptor },
            handle,
        ))
    }

    pub(crate) fn resolve<'a>(
        input: &'a CliOutput,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<&'a LiveFileHandle> {
        let view = input
            .renderer::<Self>()
            .ok_or_else(|| eyre!("Expected a live file"))?;
        let handle = input
            .live_handle()
            .ok_or_else(|| eyre!("Expected a live file handle"))?;
        let registered = executor
            .live_handles()
            .resolve_live(handle.handle_id())
            .ok_or_else(|| eyre!("Revoked or expired lease"))?;
        let file: Arc<dyn LiveHandle> = view.file.clone();
        ensure!(
            executor.live_handles().verify_lease(&view.descriptor)
                && registered.matches(&file)
                && handle.matches(&file)
                && registered.descriptor() == view.descriptor,
            "Mismatched lease"
        );
        Ok(&view.file)
    }
}

impl CliOutputValue for FileLeaseView {
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(&self.descriptor))
    }
    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn std::io::Write,
        cancellation: &CancellationScope,
    ) -> Result<()> {
        CliOutput::facet(self.descriptor.clone()).write_to(
            Some(format),
            false,
            writer,
            cancellation,
        )
    }
}
