use std::sync::atomic::{AtomicUsize, Ordering};
use teamy_cancellation::CancellationToken;

#[derive(Default)]
pub(crate) struct ProviderControl {
    active: AtomicUsize,
    force: CancellationToken,
}

impl ProviderControl {
    pub fn available(&self) -> bool {
        self.active.load(Ordering::Acquire) > 0 && !self.force.is_cancelled()
    }
    pub fn terminate(&self) -> bool {
        if !self.available() {
            return false;
        }
        self.force
            .request_cancel("Force terminate this run's provider processes");
        true
    }
    pub async fn supervise<T>(
        &self,
        work: impl Future<Output = eyre::Result<T>>,
    ) -> eyre::Result<T> {
        self.active.fetch_add(1, Ordering::AcqRel);
        let _guard = crate::provider_lease::ProviderLease(&self.active);
        tokio::select! {
            biased;
            _=self.force.cancelled()=>Err(eyre::eyre!("Dedicated provider terminated by user")),
            value=work=>value,
        }
    }
}
