use cloud_terrastodon_ctmp::CtmpControlMessage;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::ValueProvenance;
use facet_value::Value;
use std::sync::Mutex;
use std::sync::Weak;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc::Receiver;
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::channel;

#[derive(Default)]
pub(crate) struct ProviderControl {
    pub handle: Mutex<Option<Weak<dyn LiveHandle>>>,
    pub state: Mutex<Option<(Value, ValueProvenance)>>,
    commands: Mutex<Vec<(bool, Sender<CtmpControlMessage>)>>,
    active: AtomicUsize,
    force: CancellationToken,
}

impl ProviderControl {
    pub fn subscribe(&self, supported: bool) -> Receiver<CtmpControlMessage> {
        let (tx, rx) = channel(16);
        let mut entries = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|(_, tx)| !tx.is_closed());
        entries.push((supported, tx));
        rx
    }
    pub fn pause(&self, pause: bool) -> eyre::Result<()> {
        let mut entries = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|(_, tx)| !tx.is_closed());
        eyre::ensure!(
            !entries.is_empty() && entries.iter().all(|(s, _)| *s),
            "stream pause/resume unsupported by this producer"
        );
        for (_, tx) in entries.iter() {
            tx.try_send(if pause {
                CtmpControlMessage::Pause
            } else {
                CtmpControlMessage::Resume
            })?;
        }
        Ok(())
    }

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
            _=self.force.cancelled()=>Err(eyre::eyre!("Provider call terminated by user")),
            value=work=>value,
        }
    }
}

#[test]
fn supported_pause_resume() {
    let c = ProviderControl::default();
    let mut rx = c.subscribe(true);
    c.pause(true).unwrap();
    c.pause(false).unwrap();
    assert_eq!(rx.try_recv().unwrap(), CtmpControlMessage::Pause);
    assert_eq!(rx.try_recv().unwrap(), CtmpControlMessage::Resume);
}
#[test]
fn unsupported_pause() {
    let control = ProviderControl::default();
    let _rx = control.subscribe(false);
    assert!(
        control
            .pause(true)
            .unwrap_err()
            .to_string()
            .contains("unsupported")
    );
}
