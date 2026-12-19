use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Report;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::ChildStderr;
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// Continuously drain stderr so a full pipe cannot block the protocol.
/// The process shares one pipe across concurrent calls. Once it receives
/// hidden input or a second caller, subsequent bytes can no longer be
/// attributed to a single public invocation context.
pub(super) struct ProviderDiagnostics {
    caller: OnceLock<CallerPrincipal>,
    tail: Arc<Mutex<Option<VecDeque<u8>>>>,
    reader: JoinHandle<()>,
}

impl ProviderDiagnostics {
    pub(super) fn capture(mut pipe: ChildStderr) -> Self {
        let tail = Arc::new(Mutex::new(Some(VecDeque::new())));
        let buffer = tail.clone();
        let reader = tokio::spawn(async move {
            // Retain one I/O buffer of recent diagnostics, even for a single
            // unterminated line. Never buffer the stream of protocol rows here.
            let mut bytes = [0; 8192];
            loop {
                let count = match pipe.read(&mut bytes).await {
                    Ok(0) => return,
                    Ok(n) => n,
                    Err(error) => {
                        tracing::warn!(%error, "Reading provider stderr failed");
                        return;
                    }
                };
                let mut locked = buffer.lock().unwrap_or_else(|error| error.into_inner());
                if let Some(tail) = locked.as_mut() {
                    let discard = (tail.len() + count).saturating_sub(bytes.len());
                    tail.drain(..discard);
                    tail.extend(&bytes[..count]);
                }
            }
        });
        Self {
            caller: OnceLock::new(),
            tail,
            reader,
        }
    }

    pub(super) fn begin_call(&self, caller: &CallerPrincipal, lineage: &ValueProvenance) {
        if lineage.has_hidden_content() || self.caller.get_or_init(|| caller.clone()) != caller {
            self.tail
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
        }
    }

    pub(super) async fn finish(&mut self) {
        // A descendant may have inherited the pipe after the provider exited.
        match timeout(Duration::from_secs(1), &mut self.reader).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "Provider stderr reader failed"),
            Err(error) => tracing::warn!(%error, "Timed out draining provider stderr"),
        }
    }

    pub(super) fn report(&self, error: Report) -> Report {
        let mut locked = self.tail.lock().unwrap_or_else(|error| error.into_inner());
        let Some(tail) = locked.as_mut() else {
            tracing::warn!("Provider failed after processing protected input");
            return error;
        };
        let message =
            strip_ansi_escapes::strip_str(String::from_utf8_lossy(tail.make_contiguous()));
        let message = message.trim();
        if message.is_empty() {
            tracing::warn!(error = %format!("{error:#}"), "Provider failed without stderr");
            return error;
        }
        tracing::warn!(stderr = %message, error = %format!("{error:#}"), "Provider failed");
        error.wrap_err(format!("Provider stderr (tail)\n{message}"))
    }
}

impl Drop for ProviderDiagnostics {
    fn drop(&mut self) {
        self.reader.abort();
    }
}
