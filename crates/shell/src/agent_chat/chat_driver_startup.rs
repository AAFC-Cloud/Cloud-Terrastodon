use super::ChatDriverStatus;
use super::ChatStore;
use crate::AgentChatThreadId;
use crate::event_watch::EVENT_POLL_INTERVAL;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::fs::File;
use std::io::Read;
use std::io::Seek;
use std::time::Duration;
use tokio::process::Child;
use tokio::time::sleep;
use tokio::time::timeout;

/// Keep ownership while checking the driver's lock. Cancellation during
/// startup must stop this child, but a confirmed driver outlives the CLI.
pub(super) struct ChatDriverStartup(Option<Child>);

impl ChatDriverStartup {
    pub(super) async fn confirm(
        child: Child,
        store: &ChatStore,
        id: AgentChatThreadId,
        mut diagnostics: File,
    ) -> Result<ChatDriverStatus> {
        let mut pending = Self(Some(child));
        let startup = async {
            let child = pending
                .0
                .as_mut()
                .ok_or_else(|| eyre!("Missing driver process"))?;
            loop {
                tokio::select! {
                    biased;
                    result = child.wait() => {
                        let code = result.wrap_err("Waiting for the headless driver")?;
                        diagnostics.rewind()?;
                        let mut bytes = Vec::new();
                        diagnostics.take(8192).read_to_end(&mut bytes)?;
                        eyre::bail!(
                            "Headless driver exited during startup ({code}). Inspect agent chat status {id}\n{}",
                            String::from_utf8_lossy(&bytes)
                        );
                    }
                    _ = sleep(EVENT_POLL_INTERVAL) => {
                        if store.try_claim(id)?.is_none() {
                            let status = store.driver_status(id)?;
                            ensure!(status.owned, "Driver released chat {id} during startup");
                            return eyre::Ok(status);
                        }
                    }
                }
            }
        };
        let result = timeout(Duration::from_secs(10), startup)
            .await
            .wrap_err_with(|| format!("Driver startup timed out for chat {id}"))
            .and_then(|status| status);
        if result.is_err() {
            if let Some(child) = &mut pending.0
                && child.id().is_some()
                && let Err(error) = child.kill().await
            {
                tracing::warn!(%id, %error, "Stopping unconfirmed driver failed");
            }
        } else if let Some(mut child) = pending.0.take() {
            tokio::spawn(async move {
                if let Err(error) = child.wait().await {
                    tracing::warn!(%id, %error, "Waiting for headless driver failed");
                }
            });
        }
        result
    }
}

impl Drop for ChatDriverStartup {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0
            && child.id().is_some()
            && let Err(error) = child.start_kill()
        {
            tracing::warn!(%error, "Stopping cancelled driver startup failed");
        }
    }
}
